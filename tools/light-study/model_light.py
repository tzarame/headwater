"""Which light do models show in the pictures that the game itself drew? Rules against pixels. docs/formats/bsp-v20.md, 12.3 and 17.2; models.md, 7. Holds no game data.

python3 -P tools/light-study/model_light.py "<folder that contains hl2>"                  all maps, 2 processes, several minutes
python3 -P tools/light-study/model_light.py "<folder that contains hl2>" <map> [<model>]   one map, models with this in their name, whatever their material

The light is worked out at every vertex and mixed between them in values of the screen. A group is one model in one picture.
"""
import collections
import math
import multiprocessing
import os
import random
import statistics
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
import model  # noqa: E402
from check import turn  # noqa: E402
from check_light import blocked, dot, lamps  # noqa: E402
from decals import SIDES  # noqa: E402
from detail_shadows import crosses, walls  # noqa: E402
from details import U, levels, pick  # noqa: E402
from frames import pictures, sides  # noqa: E402
from gamefiles import Game, Map, clean  # noqa: E402
from samples import SUN, cube, leaf_samples  # noqa: E402

SKIP = ("$translucent", "$alphatest", "$selfillum", "$additive", "$color", "$bumpmap", "$envmap", "$detail", "$halflambert", "$lightwarp")
SURFACE, REACH, PICTURES, TRIANGLES, LEAST = 0, 220, 14, 1500, 15
CUBE, COSINE, FRONT, BOTH, NAMELESS, BAKED = "cube of the leaf alone", "lamps, surface with its cosine", "lamps, surface: front side, no cosine", "lamps, surface: both sides, no cosine", "front side, without named lamps", "light of the vertices, .vhv"
screen = lambda x: max(x, 0.0) ** (1 / 2.2)


class Shape:
    def __init__(self, game, name, whole):
        self.mdl, vvd, vtx = model.read_mdl(game.read(name)), model.read_vvd(game.read(name[:-3] + "vvd")), model.read_vtx(game.read(name[:-3] + "dx90.vtx"))
        self.point, self.vertices, self.triangles = U("<3f", game.read(name), 92), [], []
        meshes = [q for part in self.mdl["parts"] for variant in part for q in variant]
        for q, (rows, corners) in zip(meshes, vtx["levels"][0][1]):
            start = len(self.vertices)
            self.vertices += [vvd["vertices"][q["first"] + v] for v in rows]
            self.triangles += [(q["place"], [start + c for c in corners[i : i + 3]]) for i in range(0, len(corners), 3)]
        assert len(self.triangles) <= TRIANGLES
        self.looks = [self.look(game, n, whole) for n in self.mdl["materials"]]

    def look(self, game, name, whole):
        for folder in self.mdl["folders"]:
            text = (game.read(clean("materials/%s%s.vmt" % (folder, name))) or b"").decode("latin1").lower()
            words = text.replace('"', " ").split()
            if "$basetexture" in words and (whole or words[0].startswith("vertexlitgeneric") and not any(s in text for s in SKIP)):
                d = game.read(clean("materials/%s.vtf" % words[words.index("$basetexture") + 1]))
                return levels(d, 64)[0] if d and U("<i", d, 52)[0] in (13, 15) else None
        return None


def lights(m, shade, lit, point, vertices):
    """{rule: light of every vertex, values of the screen}, whether surface lamps matter, whether named lamps matter"""
    found = leaf_samples(m, point)
    if not found:
        return None
    share = [1 / (math.dist(point, p) ** 2 + 32**2) for p in found[0]]
    ways = [((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))[k] for k in range(6)]
    box = [[sum(s * v for s, v in zip(share, c)) / sum(share) for c in zip(*(cube(m.data, at, n) for at in found[1]))] for n in ways]
    near = []
    for l in lit:
        if l.kind == SUN:
            to, power = [-v for v in l.look], 1.0
        else:
            to, power = l.light(point)
            power = 1 / max(math.dist(point, l.place), 1) ** 2 if l.kind == SURFACE else power
        if power * sum(l.color) > 0.02:
            far = [a + 4000 * b for a, b in zip(point, to)] if l.kind == SUN else [a + b * (l.kind == SURFACE) for a, b in zip(l.place, l.look)]
            if not shade(point, far):
                near.append(l)
    out = {r: [] for r in (CUBE, COSINE, FRONT, BOTH, NAMELESS)}
    for p, n in vertices:
        base = [sum(n[k] ** 2 * box[2 * k + (n[k] < 0)][c] for k in range(3)) for c in range(3)]
        sums = {r: list(base) for r in out}
        for l in near:
            to, power = ([-v for v in l.look], 1.0) if l.kind == SUN else l.light(p)
            facing = max(0.0, dot(to, n))
            parts = dict.fromkeys((COSINE, FRONT, BOTH, NAMELESS), power * facing)
            if l.kind == SURFACE:
                parts[BOTH] = facing / max(math.dist(p, l.place), 1) ** 2
                parts[FRONT] = parts[NAMELESS] = parts[BOTH] if dot(to, l.look) < 0 else 0.0
            if l.style:
                parts[NAMELESS] = 0.0
            for r, v in parts.items():
                sums[r] = [a + v * b for a, b in zip(sums[r], l.color)]
        for r, v in sums.items():
            out[r].append([screen(x) for x in v])
    return out


def cross(a, b):
    return a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]


def pixels(eye, size, triangles):
    """(side, column, row) -> (distance, corner shares, what) of the nearest triangle"""
    best = {}
    for corners, what in triangles:
        a, e, f = corners[0], *([x - y for x, y in zip(c, corners[0])] for c in corners[1:])
        s = [x - y for x, y in zip(eye, a)]
        q = cross(s, e)
        for side, (ahead, right, down) in enumerate(SIDES):
            seen = [[dot([x - y for x, y in zip(c, eye)], w) for w in (ahead, right, down)] for c in corners]
            if max(v[0] for v in seen) <= 0:
                continue
            spans = [(0, size)] * 2
            if min(v[0] for v in seen) > 1:
                spans = [(max(0, int((min(v[k] / v[0] for v in seen) + 1) / 2 * size)), min(size, int((max(v[k] / v[0] for v in seen) + 1) / 2 * size) + 1)) for k in (1, 2)]
            for j in range(*spans[1]):
                for i in range(*spans[0]):
                    x, y = (i + 0.5) / size * 2 - 1, (j + 0.5) / size * 2 - 1
                    ray = [ahead[k] + right[k] * x + down[k] * y for k in range(3)]
                    h = cross(ray, f)
                    det = dot(e, h)
                    if abs(det) < 1e-9:
                        continue
                    u, v, t = dot(s, h) / det, dot(ray, q) / det, dot(f, q) / det
                    if u >= 0 and v >= 0 and u + v <= 1 and t > 0 and t < best.get((side, i, j), (1e9,))[0]:
                        best[side, i, j] = t, (1 - u - v, u, v), what, ray
    return best


def study(job):
    """[(map, model, number, flags, pixels, picture, {rule: (median game / counted in light, median error of pixels, likeness of the pattern)})]"""
    root, path, part = job
    game = Game(root)
    m, out, shapes, known = Map(game, path), [], {}, {}
    if m.version != 20:
        return out
    packed = {clean(n): (size, at) for n, (_, _, _, size, at) in m.packed().items() if n.startswith("sp_") and not n.startswith("sp_hdr")}
    lit, brushes = [l for l in lamps(m) if l.kind in (SURFACE, 1, 2, SUN) and not l.weak], walls(m)
    boxes = [[max((p[3] for p in b if p[k] > 0.999), default=1e9) for k in range(3)] + [min((-p[3] for p in b if p[k] < -0.999), default=-1e9) for k in range(3)] for b in brushes]

    def shade(a, b):
        low, high = [min(x, y) for x, y in zip(a, b)], [max(x, y) for x, y in zip(a, b)]
        return blocked(m, a, b) or any(all(low[k] < box[k] and high[k] > box[k + 3] for k in range(3)) and crosses(brush, a, b) for box, brush in zip(boxes, brushes))

    places, usable = {}, [n for n, p in enumerate(m.props) if (not part or part in clean(p["model"])) and not (p["flags"] & 1 and p["fade"][1] < 3000)]
    for key, (size, d) in pictures(m).items():
        eye = [int(v) for v in key.split("_")]
        near = [n for n in usable if math.dist(m.props[n]["origin"], eye) < REACH]
        if size >= 32 and near and not m.leaf(eye)[1]:
            places[key] = eye, size, d, near
    for key in random.Random(path).sample(sorted(places), min(len(places), 4 * PICTURES if packed else PICTURES)):
        eye, size, d, near = places[key]
        triangles = []
        for n in near:
            prop = m.props[n]
            name = clean(prop["model"])
            if name not in shapes:
                try:
                    shapes[name] = Shape(game, name, part)
                except (AssertionError, TypeError, KeyError, ValueError, IndexError):
                    shapes[name] = None  # too large, or files that are missing
            shape = shapes[name]
            if not shape or not any(shape.looks):
                continue
            if n not in known:
                way = turn(prop["angles"])
                known[n] = [([dot(row, v[:3]) + o for row, o in zip(way, prop["origin"])], [dot(row, v[3:6]) for row in way]) for v in shape.vertices], None
            skins = shape.mdl["skins"]
            for place, corners in shape.triangles:
                triangles.append(([known[n][0][c][0] for c in corners], (n, skins[min(prop["skin"], len(skins) - 1)][place], corners)))
        rows, groups = list(sides(size, d)), collections.defaultdict(list)
        for (side, i, j), (t, shares, (n, look, corners), ray) in pixels(eye, size, triangles).items():
            shape = shapes[clean(m.props[n]["model"])]
            if shape.looks[look]:
                uv = [sum(s * shape.vertices[c][6 + k] for s, c in zip(shares, corners)) for k in (0, 1)]
                texel = pick(shape.looks[look], *uv)
                if min(texel[:3]) >= 30 and not blocked(m, eye, [a + 0.99 * t * b for a, b in zip(eye, ray)]):
                    groups[n].append((shares, corners, texel, rows[side][2][j * rows[side][0] + i][:3]))
        for n, found in groups.items():
            if len(found) < LEAST:
                continue
            prop, vertices = m.props[n], known[n][0]
            if not known[n][1]:
                shape = shapes[clean(prop["model"])]
                point = prop["light"] if prop["flags"] & 2 else [dot(row, shape.point) + o for row, o in zip(turn(prop["angles"]), prop["origin"])]
                known[n] = vertices, lights(m, shade, lit, point, vertices) or {}
                if known[n][1] and "sp_%d.vhv" % n in packed:
                    size_, at = packed["sp_%d.vhv" % n]
                    colours = b"".join(c for level, c in model.read_vhv(m.data[at : at + size_])["meshes"] if level == 0)
                    known[n][1][BAKED] = [[2 * v / 255 for v in reversed(colours[4 * i : 4 * i + 3])] for i in range(len(vertices))]
            score = {}
            for rule, values in known[n][1].items():
                pairs = [(min(255, texel[k] * sum(s * values[c][k] for s, c in zip(shares, corners))), seen[k]) for shares, corners, texel, seen in found for k in range(3)]
                # does the light change over the model as in the picture
                here, there = ([v for v, (_, _, texel, seen) in zip(vs, found) if texel[1] > 60 and max(seen) < 250] for vs in ([sum(s * values[c][1] for s, c in zip(f[0], f[1])) for f in found], [f[3][1] / max(f[2][1], 1) for f in found]))
                alike = statistics.correlation(here, there) if len(here) > 40 and min(statistics.pstdev(here), statistics.pstdev(there)) > 0.02 else None
                score[rule] = statistics.median(math.log2((b + 3) / (a + 3)) * 2.2 for a, b in pairs), statistics.median(abs(a - b) for a, b in pairs), alike
            if score:
                out.append((path[5:-4], clean(prop["model"])[7:], n, prop["flags"], len(found), key, score))
    return out


def table(title, groups, rules):
    print("\n%s: %d groups, %d models, %d maps" % (title, len(groups), len({g[1] for g in groups}), len({g[0] for g in groups})))
    for r in rules:
        v = [g[-1][r] for g in groups if r in g[-1]]
        if len(v) > 3:
            alike = [x[2] for x in v if x[2] is not None]
            print("  %-40s game / counted: median %.2f, quartiles %.2f %.2f; off by 2^%.2f; pixels %.1f; pattern %.2f of %d" % (r, 2 ** statistics.median(x[0] for x in v), *(2**q for q in statistics.quantiles(x[0] for x in v)[::2]), statistics.median(abs(x[0]) for x in v), statistics.median(x[1] for x in v), statistics.median(alike or [0]), len(alike)))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    if len(sys.argv) > 2:
        rows = study((sys.argv[1], "maps/%s.bsp" % sys.argv[2], (sys.argv[3:] or [""])[0]))
        for r in rows:
            print(*r[:6], *("| %s %.2f" % (k, 2 ** v[0]) for k, v in r[-1].items()))
    else:
        with multiprocessing.get_context("fork").Pool(int(os.environ.get("JOBS", 2))) as pool:
            rows = [r for found in pool.imap_unordered(study, [(sys.argv[1], p, "") for p in Game(sys.argv[1]).maps()], 1) for r in found]
    apart = lambda g, a, b, least: a in g[-1] and b in g[-1] and abs(g[-1][a][0] - g[-1][b][0]) > least
    table("all", rows, (CUBE, COSINE, FRONT, BOTH, NAMELESS))
    table("light of a glowing surface matters", [g for g in rows if apart(g, COSINE, FRONT, 0.6) and BAKED not in g[-1]], (CUBE, COSINE, FRONT, BOTH))
    table("light of a named lamp matters", [g for g in rows if apart(g, NAMELESS, FRONT, 0.6)], (NAMELESS, FRONT, BAKED))
    table("both rules known, named lamps do not matter", [g for g in rows if BAKED in g[-1] and not apart(g, NAMELESS, FRONT, 0.1)], (CUBE, COSINE, FRONT, BAKED))
    table("same, where they differ by a half or more", [g for g in rows if apart(g, BAKED, FRONT, 0.6) and not apart(g, NAMELESS, FRONT, 0.1)], (CUBE, COSINE, FRONT, BAKED))
