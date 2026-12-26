"""How do several light samples of one leaf share a place in it? Candidates against the light stored for the vertices of models. docs/formats/bsp-v20.md, 12. Holds no game data.

python3 -P tools/light-study/samples.py "<folder that contains hl2>"      under a minute, 3 processes

Only vertices that lamps and the sun do not reach count: their light is the cube of the leaf alone.
"""
import collections
import math
import multiprocessing
import os
import random
import statistics
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
import model  # noqa: E402
from check import turn  # noqa: E402
from check_light import blocked, dot, lamps  # noqa: E402
from detail_shadows import crosses, walls  # noqa: E402
from gamefiles import Game, Map, clean  # noqa: E402

U = struct.unpack_from
PROPS, VERTICES = 130, 10  # taken at random from a map and from a model
SUN, SKY = 3, 5


def power(k, floor=1.0):
    return lambda ds, size: [1 / max(d, floor) ** k for d in ds]


# distances to the samples, diagonal of the leaf -> weights
def soft(s):
    """The weight stops growing nearer than about s units; a share of the diagonal if s is below 1"""
    return lambda ds, size: [1 / (d * d + (s if s >= 1 else s * size) ** 2) for d in ds]


# distances to the samples, diagonal of the leaf -> weights
SHAPES = {
    "nearest": lambda ds, size: [float(d == min(ds)) for d in ds],
    "all equal": lambda ds, size: [1.0] * len(ds),
    "1 / d": power(1), "1 / d^2": power(2), "1 / d^3": power(3), "1 / d^4": power(4), "1 / d^6": power(6),
    **{"1 / (d^2 + %d^2)" % s: soft(s) for s in (8, 16, 24, 32, 48, 64, 128)},
    "1 / (d^2 + (diagonal / 16)^2)": soft(1 / 16), "1 / (d^2 + (diagonal / 8)^2)": soft(1 / 8), "1 / (d^2 + (diagonal / 4)^2)": soft(1 / 4),
    "1 - d / diagonal": lambda ds, size: [max(0.0, 1 - d / size) for d in ds],
    "(1 - d / diagonal)^4": lambda ds, size: [max(0.0, 1 - d / size) ** 4 for d in ds],
    "bell, a tenth of the diagonal": lambda ds, size: [math.exp(-((d * d - min(ds) ** 2) / (0.1 * size) ** 2) / 2) for d in ds],
    "bell, 64 units": lambda ds, size: [math.exp(-((d * d - min(ds) ** 2) / 64**2) / 2) for d in ds],
    "two nearest, 1 / d": lambda ds, size: [1 / max(d, 1) if d <= sorted(ds)[min(1, len(ds) - 1)] else 0.0 for d in ds],
    "four nearest, 1 / d^2": lambda ds, size: [1 / max(d, 1) ** 2 if d <= sorted(ds)[min(3, len(ds) - 1)] else 0.0 for d in ds],
}
CHOSEN = "1 / (d^2 + 32^2)"


def cube(d, at, n):
    """Light of one sample on a surface with this normal"""
    out = [0.0] * 3
    for k in range(3):
        *c, e = U("<3Bb", d, at + 4 * (2 * k + (n[k] < 0)))
        out = [x + n[k] ** 2 * v * 2.0**e for x, v in zip(out, c)]
    return out


def leaf_samples(m, point):
    """(places of the samples, their addresses, diagonal) of the leaf that holds the point"""
    number, solid = m.leaf(point)
    count, first = U("<2H", m.data, m.lumps[52][0] + 4 * number)
    if solid or not count:
        return None
    box = U("<6h", m.data, m.lumps[10][0] + 32 * number + 8)
    at = [m.lumps[56][0] + 28 * (first + i) for i in range(count)]
    return [[box[k] + (box[k + 3] - box[k]) * m.data[a + 24 + k] / 255 for k in range(3)] for a in at], at, math.dist(box[:3], box[3:])


def study(path):
    """[(recorded, from the leaf of the vertex, from the leaf of the origin)], the last two as {shape: light}; lights are three numbers"""
    m, out, chance, known = Map(game, path), [], random.Random(path), {}
    if not m.data:
        return out
    packed = {clean(n): (size, at) for n, (_, _, _, size, at) in m.packed().items() if n.startswith("sp_") and not n.startswith("sp_hdr")}
    if not packed:
        return out
    lights, brushes = [l for l in lamps(m) if l.kind != SKY and not l.weak and l.style == 0], walls(m)
    boxes = [[max((p[3] for p in b if p[k] > 0.999), default=1e9) for k in range(3)] + [min((-p[3] for p in b if p[k] < -0.999), default=-1e9) for k in range(3)] for b in brushes]

    def shaded(a, b):
        low, high = [min(x, y) for x, y in zip(a, b)], [max(x, y) for x, y in zip(a, b)]
        return blocked(m, a, b) or any(all(low[k] < box[k] and high[k] > box[k + 3] for k in range(3)) and crosses(brush, a, b) for box, brush in zip(boxes, brushes))

    numbers = [n for n in range(len(m.props)) if "sp_%d.vhv" % n in packed]
    for number in chance.sample(numbers, min(PROPS, len(numbers))):
        prop, (size, at) = m.props[number], packed["sp_%d.vhv" % number]
        name = clean(prop["model"])
        if name not in known:
            mdl, vvd = model.read_mdl(game.read(name)), model.read_vvd(game.read(name[:-3] + "vvd"))
            vtx = model.read_vtx(game.read(name[:-3] + "dx90.vtx"))
            meshes = [q for part in mdl["parts"] for variant in part for q in variant]
            known[name] = [vvd["vertices"][q["first"] + v] for q, (rows, _) in zip(meshes, vtx["levels"][0][1]) for v in rows]
        vertices = known[name]
        colours = b"".join(c for level, c in model.read_vhv(m.data[at : at + size])["meshes"] if level == 0)
        assert len(colours) == 4 * len(vertices)
        way, middle = turn(prop["angles"]), leaf_samples(m, prop["origin"])
        for i in chance.sample(range(len(vertices)), min(VERTICES, len(vertices))):
            n = [dot(row, vertices[i][3:6]) for row in way]
            p = [dot(row, vertices[i][:3]) + o + 0.5 * k for row, o, k in zip(way, prop["origin"], n)]
            found = leaf_samples(m, p)
            seen = [(2 * v / 255) ** 2.2 for v in reversed(colours[4 * i : 4 * i + 3])]
            if not found or len(found[1]) < 2 or max(seen) > 3.5 or max(seen) < 0.002:
                continue
            limit, reached = 0.02 * sum(seen), False
            for l in lights:
                if l.kind == SUN:
                    to, share = [-v for v in l.look], 1.0
                else:
                    to, share = l.light(p)
                if share * max(0, dot(to, n)) * sum(l.color) > limit:
                    far = [a + 4000 * b for a, b in zip(p, to)] if l.kind == SUN else [a - b for a, b in zip(l.place, to)]
                    if not shaded(p, far):
                        reached = True
                        break
            if reached:
                continue
            both = []
            for places, at_, size_ in (found, middle or found):
                here = p if places is found[0] else prop["origin"]
                ds, faces = [math.dist(here, q) for q in places], [cube(m.data, a, n) for a in at_]
                both.append({})
                for shape, rule in SHAPES.items():
                    ws = rule(ds, max(size_, 1))
                    both[-1][shape] = [sum(w * f[k] for w, f in zip(ws, faces)) / (sum(ws) or 1) for k in range(3)]
            lights_ = [sum(cube(m.data, a, n)) for a in found[1]]
            out.append((path, seen, *both, max(lights_) / max(min(lights_), 1e-6), number, (found[0], lights_, max(found[2], 1))))
    return out


def miss(row, which, shape):
    return abs(math.log2(max(sum(row[which][shape]), 1e-6) / sum(row[1])))


def error(rows, which, shape):
    """Middle distance from the recorded light, in powers of two; the same for brightness on the screen in 255 steps, mean"""
    steps = [255 * abs((sum(r[which][shape]) / 3) ** (1 / 2.2) - (sum(r[1]) / 3) ** (1 / 2.2)) for r in rows]
    return statistics.median(miss(r, which, shape) for r in rows), statistics.mean(steps)


def flicker(rows):
    """A thing moves through the leaf by 8 units: how much of the light changes, the worst 1 of 100"""
    chance, out = random.Random(1), {}
    for shape, rule in SHAPES.items():
        changes = []
        for r in rows[::7]:
            places, lights, size = r[6]
            low, high = [min(p[k] for p in places) for k in range(3)], [max(p[k] for p in places) for k in range(3)]
            a = [chance.uniform(x, y) for x, y in zip(low, high)]
            way = [chance.gauss(0, 1) for _ in range(3)]
            b = [x + 8 * w / math.hypot(*way) for x, w in zip(a, way)]
            one, two = (sum(w * v for w, v in zip(ws, lights)) / sum(ws) for ws in (rule([math.dist(p, q) for q in places], size) for p in (a, b)))
            changes.append(abs(math.log2(max(two, 1e-6) / max(one, 1e-6))))
        out[shape] = sorted(changes)[len(changes) * 99 // 100]
    return out


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    with multiprocessing.get_context("fork").Pool(3) as pool:
        rows = [r for part in pool.imap(study, game.maps()) for r in part]
    unlike = [r for r in rows if r[4] > 1.5]
    print("vertices without lamps in leaves with several samples: %d on %d maps; the samples differ by more than half: %d" % (len(rows), len({r[0] for r in rows}), len(unlike)))
    print("%-32s %-23s | %-23s | %-23s | %-12s | %s" % ("", "leaf of the vertex", "samples differ by half", "same, model's origin", "worst change", "maps where nearer than the chosen"))
    changes, maps = flicker(unlike), sorted({r[0] for r in unlike})
    for shape in SHAPES:
        better = sum(statistics.mean(miss(r, 2, shape) - miss(r, 2, CHOSEN) for r in unlike if r[0] == m) < 0 for m in maps)
        print("%-32s %s | %12.3f | %d" % (shape, " | ".join("off %.3f  steps %5.1f" % e for e in (error(rows, 2, shape), error(unlike, 2, shape), error(unlike, 3, shape))), changes[shape], better))
