"""How close is the nearest thing that the game shows? Walls that stand close to the places of its own pictures. docs/formats/bsp-v20.md, 17.2. Holds no game data.

python3 -P tools/light-study/near.py "<folder that contains hl2>"      13 minutes, 3 processes

A pixel counts if the wall in front and the one behind it differ much in colour. Colour: `reflectivity` of the texture times the average light of the face.
Depth is measured along the view axis of the side.
"""
import collections
import multiprocessing
import os
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from check_light import dot  # noqa: E402
from decals import SIDES  # noqa: E402
from details import U, hit  # noqa: E402
from frames import pictures, sides  # noqa: E402
from gamefiles import Game, Map  # noqa: E402

FAR, SKY, GLASS, UNSEEN = 16, 0x2 | 0x4, 0x10, 0x40 | 0x80 | 0x200


def colour(m, face, info):
    d, at = m.data, lambda lump: m.lumps[lump][0]
    start = U("<i", d, at(7) + 56 * face + 20)[0]
    if start < 0:
        return None
    paint, light = U("<3f", d, at(2) + 32 * U("<i", d, at(6) + 72 * info + 68)[0]), [0.0] * 3
    for i in range(sum(s != 255 for s in d[at(7) + 56 * face + 16 : at(7) + 56 * face + 20])):
        *c, power = U("<3Bb", d, at(8) + start - 4 * (i + 1))
        light = [a + b * 2.0**power for a, b in zip(light, c)]
    return [min(255, 255 * max(0, a * b / 255) ** (1 / 2.2)) for a, b in zip(paint, light)]


def study(job):
    """[(depth, whether the near wall is shown, place)]"""
    root, path = job
    m, out, faces = Map(Game(root), path), [], []
    if m.version != 20:
        return out
    d, at = m.data, lambda lump: m.lumps[lump][0]
    first, count = U("<2i", d, at(14) + 40)
    for f in range(first, first + count):
        plane, edge, edges, info, bent = U("<H2xihhh", d, at(7) + 56 * f)
        flags = U("<i", d, at(6) + 72 * info + 64)[0] if info >= 0 else UNSEEN
        if bent < 0 and not flags & (UNSEEN | GLASS):
            corners = [U("<3f", d, at(3) + 12 * U("<2H", d, at(12) + 4 * abs(q))[q < 0]) for q in U("<%di" % edges, d, at(13) + 4 * edge)]
            faces.append((U("<4f", d, at(1) + 20 * plane), corners, flags & SKY, colour(m, f, info)))
    for key, (size, file) in pictures(m).items():
        eye = [int(v) for v in key.split("_")]
        grid = [(i / 2 - 0.75, j / 2 - 0.75) for i in range(4) for j in range(4)]
        ray = lambda s, x, y: [a + x * b + y * c for a, b, c in zip(*s)]
        if size < 32 or m.leaf(eye)[1] or not any(hit(m, eye, [a + FAR * b for a, b in zip(eye, ray(s, x, y))])[0] for s in SIDES for x, y in grid):
            continue
        ahead = [(n, dot(n[:3], eye) - n[3], corners, sky, paint) for n, corners, sky, paint in faces if dot(n[:3], eye) - n[3] > 0.01]
        for side, (w, _, pixels) in zip(SIDES, sides(size, file)):
            seen = [(n, h, [[dot([a - b for a, b in zip(c, eye)], axis) for axis in side] for c in corners], sky, paint) for n, h, corners, sky, paint in ahead]
            seen = [s for s in seen if max(c[0] for c in s[2]) > 0.01]
            for j in range(1, size, 4):
                for i in range(1, size, 4):
                    x, y = (i + 0.5) / size * 2 - 1, (j + 0.5) / size * 2 - 1
                    way, found = ray(side, x, y), []
                    for n, h, corners, sky, paint in seen:
                        fall = dot(n[:3], way)
                        if fall < -1e-9:
                            turns = [a[0] * (b[1] * y - b[2] * x) - a[1] * (b[0] * y - b[2]) + a[2] * (b[0] * x - b[1]) for a, b in zip(corners, corners[1:] + corners[:1])]
                            if min(turns) >= 0 or max(turns) <= 0:
                                found.append((-h / fall, sky, paint))
                    found.sort(key=lambda v: v[0])
                    behind = next((v for v in found[1:] if v[0] > found[0][0] + 4), None)
                    if not behind or found[0][0] > FAR or behind[1] or not behind[2] or not found[0][2]:
                        continue
                    one, two = found[0][2], behind[2]
                    if sum(abs(a - b) for a, b in zip(one, two)) < 75:
                        continue
                    a, b = (sum(abs(p - q) for p, q in zip(pixels[j * w + i], v)) for v in (one, two))
                    if min(a, b) < 0.5 * max(a, b):
                        out.append((found[0][0], a < b, (path, key)))
    return out


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    table = collections.defaultdict(lambda: ([0, 0], set()))
    with multiprocessing.get_context("fork").Pool(3) as pool:
        for rows in pool.imap_unordered(study, [(sys.argv[1], p) for p in Game(sys.argv[1]).maps()], 1):
            for depth, near, place in rows:
                cell = table[int(depth * 5 + 1e-3) / 5]
                cell[0][near] += 1
                cell[1].add(place)
    print("depth from   the wall   what is behind   places")
    for depth, ((behind, near), places) in sorted(table.items()):
        print("%10.1f %10d %16d %8d" % (depth, near, behind, len(places)))
