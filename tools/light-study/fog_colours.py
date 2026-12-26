"""Which way does the fog with two colours (fogblend) look, and how do they mix? The two colours against the sky at the horizon. docs/formats/materials.md, 10.10. Holds no game data.

python3 -P tools/light-study/fog_colours.py "<folder that contains hl2>"      2 seconds
"""
import collections
import math
import os
import re
import statistics
import struct
import sys

sys.path[:0] = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", n) for n in ("model-study", "map-study")]
from check_maps import load  # noqa: E402
from draw import read_vtf  # noqa: E402
from gamefiles import Game, clean  # noqa: E402

# side -> direction of a place in the picture, u from 0 to 1: bsp-v20.md, 16.1
SIDES = {"rt": lambda u: (1, 1 - 2 * u), "ft": lambda u: (1 - 2 * u, -1), "lf": lambda u: (-1, 2 * u - 1), "bk": lambda u: (2 * u - 1, 1)}
# cosine between the look and the direction -> share of fogcolor
MIXES = {
    "half and half the cosine": lambda c: 0.5 + 0.5 * c,
    "the cosine, none behind": lambda c: max(0.0, c),
    "even by the angle": lambda c: 1 - math.acos(max(-1.0, min(1.0, c))) / math.pi,
    "square of the first": lambda c: (0.5 + 0.5 * c) ** 2,
    "root of the first": lambda c: math.sqrt(max(0.0, 0.5 + 0.5 * c)),
    "no way between": lambda c: float(c > 0),
}


def picture(game, name):
    text = game.read("materials/skybox/%s.vmt" % name) or b""
    base = re.search(r'(?i)\$basetexture"?\s+"?([^"\r\n]+)', text.decode("latin1"))
    d = game.read("materials/%s.vtf" % clean(base[1].strip())) if base else None
    if not d:
        return None
    (w, h), kind = struct.unpack_from("<2H", d, 16), struct.unpack_from("<i", d, 52)[0]
    if kind == 3:  # blue, green, red; the largest level lies last
        d = d[len(d) - 3 * w * h :]
        return w, h, [(d[i + 2], d[i + 1], d[i]) for i in range(0, len(d), 3)]
    return read_vtf(d) if kind in (13, 15) else None


def horizon(game, sky):
    """[(direction, colour)] a little above the horizon"""
    out = []
    for side, way in SIDES.items():
        found = picture(game, sky + side) or picture(game, sky.removesuffix("_hdr") + side)
        if not found:
            return None
        w, h, pixels = found
        for k in range(24):
            u = (k + 0.5) / 24
            x, y = way(u)
            size = math.hypot(x, y)
            row = int((1 - 0.03 * size) * h * (0.5 if w == h else 1))  # a picture twice as wide as high ends at the horizon
            near = [pixels[min(h - 1, max(0, row + j)) * w + min(w - 1, max(0, int(u * w) + i))] for j in (-1, 0, 1) for i in range(-4, 5)]
            out.append(((x / size, y / size), [sum(p[c] for p in near) / len(near) for c in range(3)]))
    return out


def miss(sky, one, other, toward, mix):
    """mean difference in steps of 255, after one common factor: fog may be darker than the sky as a whole"""
    fog = [[b + (a - b) * mix(x * toward[0] + y * toward[1]) for a, b in zip(one, other)] for (x, y), _ in sky]
    scale = sum(p * q for f, (_, s) in zip(fog, sky) for p, q in zip(f, s)) / sum(p * p for f in fog for p in f)
    return sum(abs(scale * p - q) for f, (_, s) in zip(fog, sky) for p, q in zip(f, s)) / 3 / len(sky)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    game, seen = Game(sys.argv[1]), {}
    for name, (_, entities) in load(game).items():
        for e in entities:
            k = e.keys
            if e.kind != "env_fog_controller" or k.get("fogblend") != "1" or k.get("fogenable") != "1":
                continue
            pitch, yaw = (float(v) for v in k.get("angles", "0 0 0").split()[:2])
            by_angles = k.get("use_angles") == "1"
            toward = (math.cos(math.radians(yaw)), math.sin(math.radians(yaw))) if by_angles else [float(v) for v in k.get("fogdir", "0 0 0").split()[:2]]
            colours = [tuple(float(v) for v in k[c].split()) for c in ("fogcolor", "fogcolor2")]
            # 1 0 0 is what the editor writes by itself: it says nothing
            is_said = not pitch if by_angles else math.hypot(*toward) and k["fogdir"] != "1 0 0"
            if is_said and math.dist(*colours) > 25:
                size = math.hypot(*toward)
                seen.setdefault((entities[0].keys["skyname"].lower(), "angles" if by_angles else "fogdir", tuple(v / size for v in toward), *colours), name)
    votes, marks = collections.Counter(), collections.defaultdict(list)
    print("%-18s %-7s %8s %8s" % ("map", "key", "as said", "reversed"))
    for (sky, key, toward, one, other), name in sorted(seen.items(), key=lambda x: x[1]):
        around = horizon(game, sky)
        if around is None:
            continue
        first = MIXES["half and half the cosine"]
        said, back = (miss(around, one, other, [s * v for v in toward], first) for s in (1, -1))
        votes[key, "as said" if said < back else "reversed"] += 1
        print("%-18s %-7s %8.1f %8.1f" % (name, key, said, back))
        for title, mix in MIXES.items():
            marks[title].append(miss(around, one, other, [(1 if said < back else -1) * v for v in toward], mix))
    print(dict(votes))
    fits = [i for i, v in enumerate(marks["half and half the cosine"]) if v < 15]
    for title, values in marks.items():
        print("%-26s all %d maps %.1f, the %d where both colours are in the sky %.1f" % (title, len(values), statistics.mean(values), len(fits), statistics.mean(values[i] for i in fits)))
