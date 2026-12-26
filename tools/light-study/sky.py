"""Which part of a side of the sky does its picture take? The sky files against the pictures that the game itself drew. docs/formats/bsp-v20.md, 16.1. Holds no game data.

python3 -P tools/light-study/sky.py "<folder that contains hl2>" [<map> …]      without maps: every map, one for each sky; about a minute

"whole": the picture fills the side. "upper half": it fills the upper half and its last row goes on below, as `scale 1 2` says.
The errors are medians over the pixels that see a sky surface, in steps of 255.
"""
import os
import re
import statistics
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from check_light import dot  # noqa: E402
from decals import SIDES  # noqa: E402
from details import U, hit, pick  # noqa: E402
from draw import read_vtf  # noqa: E402
from frames import pictures, sides  # noqa: E402
from gamefiles import Game, Map  # noqa: E402

SKY, PICTURES, LOWEST = 0x2 | 0x4, 40, 0.25
# side -> direction, right and up on its picture
LOOKS = {"rt": ((1, 0, 0), (0, -1, 0), (0, 0, 1)), "ft": ((0, -1, 0), (-1, 0, 0), (0, 0, 1)), "lf": ((-1, 0, 0), (0, 1, 0), (0, 0, 1)),
         "bk": ((0, 1, 0), (1, 0, 0), (0, 0, 1)), "up": ((0, 0, 1), (0, -1, 0), (-1, 0, 0))}


def picture(d):
    """Largest level of a file, DXT or plain"""
    if U("<i", d, 52)[0] in (13, 15):
        return read_vtf(d)
    size, (r, g, b) = {0: (4, (0, 1, 2)), 2: (3, (0, 1, 2)), 3: (3, (2, 1, 0)), 12: (4, (2, 1, 0)), 16: (4, (2, 1, 0))}[U("<i", d, 52)[0]]
    w, h = U("<2H", d, 16)
    rows = d[-w * h * size :]
    return w, h, [(rows[i + r], rows[i + g], rows[i + b]) for i in range(0, len(rows), size)]


def is_sky(m, p):
    """Does a sky surface of the leaf hold the point"""
    d, at = m.data, lambda lump: m.lumps[lump][0]
    first, count = U("<2H", d, at(10) + 32 * m.leaf(p)[0] + 20)
    for face in U("<%dH" % count, d, at(16) + 2 * first):
        plane, info = U("<H8xh", d, at(7) + 56 * face)
        *n, far = U("<4f", d, at(1) + 20 * plane)
        if info >= 0 and abs(dot(n, p) - far) < 1 and U("<i", d, at(6) + 72 * info + 64)[0] & SKY:
            return True
    return False


def study(game, path, name, m):
    files, errors = {}, {s: ([], []) for s in LOOKS}
    for side in LOOKS:
        text = game.read("materials/skybox/%s%s.vmt" % (name, side)).decode("latin1").lower()
        files[side] = picture(game.read("materials/%s.vtf" % re.search(r'\$basetexture"?\s+"([^"]+)', text)[1])), "$basetexturetransform" in text
    for key, (size, d) in sorted(pictures(m).items())[:PICTURES]:
        eye = [int(v) for v in key.split("_")]
        if size < 32 or m.leaf(eye)[1]:
            continue
        for (ahead, right, down), (w, _, pixels) in zip(SIDES, sides(size, d)):
            for j in range(2, size, 4):
                for i in range(2, size, 4):
                    way = [a + ((i + 0.5) / size * 2 - 1) * b + ((j + 0.5) / size * 2 - 1) * c for a, b, c in zip(ahead, right, down)]
                    end, _ = hit(m, eye, [a + 40000 * b for a, b in zip(eye, way)])
                    seen = pixels[j * w + i][:3]
                    if max(seen) <= 8 or end is None or not is_sky(m, [a - 0.2 * b for a, b in zip(end, way)]):
                        continue
                    side = max(LOOKS, key=lambda s: dot(LOOKS[s][0], way))
                    n, x, y = (dot(v, way) for v in LOOKS[side])
                    if n < max(abs(x), abs(y)) or side != "up" and y < LOWEST * n:
                        continue  # looks at the lower side, or at what stands on the horizon in the 3D sky
                    u, v = min((x / n + 1) / 2, 0.999), min((1 - y / n) / 2, 0.999)
                    for k, row in enumerate((v, min(2 * v, 0.999))):
                        errors[side][k].append(sum(abs(a - b) for a, b in zip(seen, pick(files[side][0], u, row))) / 3)
    for side, (whole, half) in errors.items():
        if len(whole) > 20:
            (w, h, _), has = files[side]
            print("%-20s %-24s %s %4dx%-4d %-12s whole %5.1f, upper half %5.1f, pixels %d" % (path[5:-4], name, side, w, h, "transform" if has else "no transform", statistics.median(whole), statistics.median(half), len(whole)), flush=True)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    game, known = Game(sys.argv[1]), set()
    for path in ["maps/%s.bsp" % n for n in sys.argv[2:]] or game.maps():
        m = Map(game, path)
        name = next((e.get("skyname", "").lower() for e in m.entities()), "") if m.version == 20 else ""
        if name and (sys.argv[2:] or name not in known) and game.read("materials/skybox/%srt.vmt" % name):
            known.add(name)
            study(game, path, name, m)
