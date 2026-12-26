"""How exact the numbers of the maps are, how small their steps and slits get, and how far from the middle of a swimmer the edges are: docs/behaviour/movement.md, 13.1 and 14. Holds no game data.

python3 -P tools/map-study/clearance.py "<folder that holds hl2>" [exact] [edges]      about 10 seconds
"""
import collections
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "model-study")]
from gamefiles import Game, Map  # noqa: E402
from waters import ITEMS, Columns  # noqa: E402

U = struct.unpack_from
BESIDE = 256  # brushes are compared within squares of this size


def octaves(values):
    """how many values lie from one power of two to the next"""
    count = collections.Counter(math.floor(math.log2(v)) for v in values)
    return " ".join("2^%d: %d" % (k, count[k]) for k in range(min(count), max(count) + 1))


def exact(game):
    """The clearance has to be larger than the error of the numbers and smaller than the smallest step or slit that somebody built.
    The rule: the middle between the two on a scale of powers, then the nearest power of two."""
    largest, steps, slits = 0, [], []
    for path in game.maps():
        m = Map(game, path)
        if not m.data:
            continue
        d, at, size = m.data, [x[0] for x in m.lumps], [x[1] for x in m.lumps]
        planes = [U("<4f", d, p) for p in range(at[1], at[1] + size[1], 20)]
        largest = max(largest, max(abs(c) for p in range(at[3], at[3] + size[3], 12) for c in U("<3f", d, p)), max(abs(p[3]) for p in planes))
        boxes, near = [], collections.defaultdict(list)
        for b in range(at[18], at[18] + size[18], 12):
            first, count, contents = U("<3i", d, b)
            sides = [planes[U("<H", d, s)[0]] for s in range(at[19] + 8 * first, at[19] + 8 * (first + count), 8) if not U("<H", d, s + 6)[0]]
            if not contents & 1 or any(max(map(abs, p[:3])) < 0.9999 for p in sides):
                continue
            low = [max((-p[3] for p in sides if p[k] < -0.9999), default=-1e9) for k in range(3)]
            high = [min((p[3] for p in sides if p[k] > 0.9999), default=1e9) for k in range(3)]
            if max(map(abs, low + high)) < 1e8 and max(high[0] - low[0], high[1] - low[1]) < 4096:
                for x in range(int((low[0] - 1) // BESIDE), int((high[0] + 1) // BESIDE) + 1):
                    for y in range(int((low[1] - 1) // BESIDE), int((high[1] + 1) // BESIDE) + 1):
                        near[x, y].append(len(boxes))
                boxes.append((low, high))
        for i, j in {(i, j) for cell in near.values() for i in cell for j in cell if i < j}:
            (a, b), (e, f) = boxes[i], boxes[j]
            apart = [max(e[k] - b[k], a[k] - f[k]) for k in range(3)]
            if max(apart) <= 0.01 and 0 < abs(b[2] - f[2]) <= 20:
                steps.append(abs(b[2] - f[2]))
            for k in (0, 1):  # two walls that stand side by side
                if 0 < apart[k] <= 48 and apart[1 - k] < -8 and apart[2] < -32:
                    slits.append(apart[k])
    error, least = 2.0 ** (math.floor(math.log2(largest)) - 23), min(steps + slits)
    print("largest number of a map %.0f, there the next 32-bit number is %.5f away" % (largest, error))
    print("steps between level tops side by side:", octaves(steps))
    print("slits between walls side by side:", octaves(slits))
    middle = math.sqrt(error * least)
    print("smallest step %.4f, smallest slit %.4f; between %.5f and %.4f the middle is %.5f, the nearest power of two 1/%d" % (min(steps), min(slits), error, least, middle, 2 ** round(-math.log2(middle))))


def spans(c, x, y):
    """solid pieces of the vertical line, low and high ends"""
    for k in c.under.get((int(x // ITEMS), int(y // ITEMS)), ()):
        planes, kind, _ = c.shapes[k]
        low, high = (1, 0) if kind == "water" else (-1e9, 1e9)
        for a, b, z, d in planes:
            rest = d - a * x - b * y
            if z > 1e-6:
                high = min(high, rest / z)
            elif z < -1e-6:
                low = max(low, rest / z)
            elif rest < 0:
                high = -2e9
        if high - low > 0.01:
            yield low, high


def ahead(c, start, way, surface, height, half=15):
    """units from the middle of a swimmer who touches the wall to the edge above it"""
    at = lambda s, t: list(spans(c, start[0] + way[0] * s - way[1] * t + 0.13, start[1] + way[1] * s + way[0] * t + 0.17))
    hits = lambda s: any(low < surface + 12 and high > surface - 26 for t in range(-half, half + 1, 5) for low, high in at(s + half, t))
    stop = next(s for s in range(1, 200) if hits(s))
    for s in range(stop - 1, 200):
        column = at(s, 0)
        if any(abs(h - surface - height) < 8 and not any(a < h + 36 and b > h + 0.5 for a, b in column) for _, h in column):
            return s - stop + 1


def edges(game):
    a, b = Columns(game, "d1_canals_01a"), Columns(game, "d1_canals_03")
    for name, c, start, way, surface, height in (
        ("01a, gate", a, (-2432, 4600), (0, 1), -96, 24), ("01a, side tunnel", a, (-2290, 4472), (1, 0), -96, 49), ("01a, pipe", a, (-4990, 8960), (-1, 0), 0, 20),
        ("03, well", b, (-460, -528), (-1, 0), -1052, 34), ("03, northern edge", b, (-2600, 0), (0, 1), -1192, 56), ("03, planks", b, (-2600, -120), (0, -1), -1192, 56)):
        print("%-20s %d" % (name, ahead(c, start, way, surface, height)))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    one = Game(sys.argv[1])
    for part in sys.argv[2:] or ["exact", "edges"]:
        {"exact": exact, "edges": edges}[part](one)
