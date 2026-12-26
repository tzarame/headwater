"""Repeats the proofs of docs/formats/bsp-v20.md, section 17.1, on pictures that the game itself drew. Holds no game data.

python3 -P tools/light-study/decals.py "<folder that contains hl2>" [map ...]

Without maps it takes five of them, about a minute. Every test compares the frame with the wall that should be there,
first without the decal and then with it under one of the rules; the number is the correlation of the two changes.
"""
import collections
import math
import os
import re
import statistics
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "model-study")]
from check_light import blocked, dot  # noqa: E402
from draw import read_vtf  # noqa: E402
from frames import pictures, sides  # noqa: E402
from gamefiles import Game, Map, clean  # noqa: E402

MAPS = ["background01", "d1_trainstation_04", "d2_coast_03", "d2_prison_03", "d3_c17_10b"]
# direction, right and down of the six sides: textures.md, section 8
SIDES = [((1, 0, 0), (0, 0, -1), (0, -1, 0)), ((-1, 0, 0), (0, 0, 1), (0, -1, 0)), ((0, 1, 0), (1, 0, 0), (0, 0, 1)),
         ((0, -1, 0), (1, 0, 0), (0, 0, -1)), ((0, 0, 1), (1, 0, 0), (0, -1, 0)), ((0, 0, -1), (-1, 0, 0), (0, -1, 0))]
HIDDEN = 0x2 | 0x4 | 0x40 | 0x80 | 0x100 | 0x200
STEEP = 0.75  # |z| of the normal from which a surface counts as a floor or a ceiling
LINEAR = [(i / 255) ** 2.2 for i in range(256)]
TURNS = {"0": (1, 0, 0, 1), "90": (0, 1, -1, 0), "180": (-1, 0, 0, -1), "270": (0, -1, 1, 0), "mirrored": (-1, 0, 0, 1)}


def cross(a, b):
    return a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]


def axes(n):
    """Right and up of the picture on a surface: the rule under test"""
    up = (0, 0, 1) if abs(n[2]) <= STEEP else (0, 1, 0) if n[2] > 0 else (0, -1, 0)
    up = [a - dot(up, n) * b for a, b in zip(up, n)]
    up = [a / math.hypot(*up) for a in up]
    return cross(up, n), up


class Materials:
    def __init__(self, game):
        self.game, self.known = game, {}

    def text(self, name, packed, depth=0):
        d = packed.get("materials/%s.vmt" % name) or self.game.read("materials/%s.vmt" % name)
        if d is None or depth > 4:
            return "", {}
        t = re.sub(r"//[^\n]*", "", d.decode("latin1")).replace("\\", "/")
        keys = {k.lower(): v for k, v in reversed(re.findall(r'(?m)^\s*"?(\$?\w+)"?[ \t]+"?([^"\r\n]*?)"?\s*$', t))}
        shader = re.search(r"\w+", t)[0].lower()
        if "include" in keys:
            shader, base = self.text(re.sub(r"^materials/|\.vmt$", "", clean(keys["include"])), packed, depth + 1)
            keys = {**base, **keys}
        return shader, keys

    def load(self, name, packed):
        """(shader, keys, full size, small picture) or None"""
        if name not in self.known:
            shader, keys = self.text(name, packed)
            d = self.game.read("materials/%s.vtf" % clean(keys["$basetexture"])) if "$basetexture" in keys else None
            self.known[name] = None
            if d and struct.unpack_from("<i", d, 52)[0] in (13, 15):
                self.known[name] = shader, keys, struct.unpack_from("<2H", d, 16), small(d)
        return self.known[name]


def small(d, limit=64):
    """Cuts the large levels off: they lie at the end of the file"""
    w, h, frames = *struct.unpack_from("<2H", d, 16), struct.unpack_from("<H", d, 24)[0]
    kind, levels = struct.unpack_from("<iB", d, 52)
    while max(w, h) > limit and levels > 1:
        d = d[: len(d) - ((w + 3) // 4) * ((h + 3) // 4) * {13: 8, 15: 16}[kind] * frames]
        w, h, levels = max(1, w // 2), max(1, h // 2), levels - 1
    head = bytearray(d[:64])
    struct.pack_into("<2H", head, 16, w, h)
    head[56] = levels
    return read_vtf(bytes(head) + d[64:])


class Walls:
    """Drawn flat surfaces of the world"""

    def __init__(self, m):
        self.d, self.at = d, at = m.data, [x[0] for x in m.lumps]
        first, count = struct.unpack_from("<2i", d, at[14] + 40)
        self.cells = collections.defaultdict(list)
        for i in range(first, first + count):
            plane, edge, edges, info, bent = struct.unpack_from("<H2xihhh", d, at[7] + 56 * i)
            t = struct.unpack_from("<16f2i", d, at[6] + 72 * info)
            name, w, h = struct.unpack_from("<12x3i", d, at[2] + 32 * t[17])
            start = at[43] + struct.unpack_from("<i", d, at[44] + 4 * name)[0]
            name = d[start : d.find(b"\0", start)].decode("latin1").lower()
            if bent >= 0 or t[16] & HIDDEN or name.startswith("tools/"):
                continue
            corners = [struct.unpack_from("<3f", d, at[3] + 12 * struct.unpack_from("<2H", d, at[12] + 4 * abs(q))[q < 0])
                       for q in struct.unpack_from("<%di" % edges, d, at[13] + 4 * edge)]
            face = i, struct.unpack_from("<4f", d, at[1] + 20 * plane), corners, t, name, (w, h)
            low, high = ([int(f(c[k] for c in corners)) // 128 for k in range(3)] for f in (min, max))
            for x in range(low[0], high[0] + 1):
                for y in range(low[1], high[1] + 1):
                    for z in range(low[2], high[2] + 1):
                        self.cells[x, y, z].append(face)

    def near(self, p, r):
        low, high = ([int(v + s) // 128 for v in p] for s in (-r - 1, r + 1))
        return {f[0]: f for x in range(low[0], high[0] + 1) for y in range(low[1], high[1] + 1) for z in range(low[2], high[2] + 1)
                for f in self.cells.get((x, y, z), ())}.values()


def flat(face, point, right, up):
    return [(dot(right, w), dot(up, w)) for w in ([a - b for a, b in zip(c, point)] for c in face[2])]


def holds(corners, a, b):
    turn = [(q[0] - p[0]) * (b - p[1]) - (q[1] - p[1]) * (a - p[0]) for p, q in zip(corners, corners[1:] + corners[:1])]
    return max(turn) < 1 or min(turn) > -1


def look(m, walls, materials, packed, eye, size, frame, point, n, faces, reach):
    """Pixels that see the plane near the point: (seen, [(right, up, number of the face, light, colour of the wall)])"""
    right, up = axes(n)
    shapes = [(f, flat(f, point, right, up)) for f in faces]
    away, rows = [a - b for a, b in zip(eye, point)], []
    height = dot(away, n)
    for (ahead, side, down), (_, _, pixels) in zip(SIDES, frame):
        if dot(ahead, n) > 0.99:
            continue
        for at in range(size * size):
            samples = []
            for i, j in ((0.5, 0.5), (0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)):
                s, t = (at % size + i) / size * 2 - 1, (at // size + j) / size * 2 - 1
                way = [a + s * b + t * c for a, b, c in zip(ahead, side, down)]
                fall = dot(way, n)
                if fall > -0.05:
                    break
                q = [a - b * height / fall for a, b in zip(away, way)]
                a, b = dot(q, right), dot(q, up)
                if max(abs(a), abs(b)) > reach:
                    break
                face = next((f for f, corners in shapes if holds(corners, a, b)), None)
                place = [x + y for x, y in zip(q, point)]
                if face is None or not samples and blocked(m, eye, [x + y for x, y in zip(place, n)]):
                    break
                samples.append((a, b, face[0], *wall(walls, materials, packed, face, place)))
                if samples[-1][3] is None:
                    break
            else:
                rows.append((pixels[at][:3], samples))
    return rows


def wall(walls, materials, packed, face, p):
    """Light of style 0 and colour of the surface"""
    d, t, m = walls.d, face[3], materials.load(face[4], packed)
    style, light, s0, t0, w, h = struct.unpack_from("<B3xi4x4i", d, walls.at[7] + 56 * face[0] + 16)
    if m is None or style == 255 or light < 0:
        return None, None
    s, r = (min(top, max(0, round(dot(t[k : k + 3], p) + t[k + 3]) - low)) for k, low, top in ((8, s0, w), (12, t0, h)))
    *c, power = struct.unpack_from("<3Bb", d, walls.at[8] + light + 4 * (r * (w + 1) + s))
    return [v * 2.0**power / 255 for v in c], [LINEAR[v] for v in pick(m[3], *((dot(t[k : k + 3], p) + t[k + 3]) / full % 1 for k, full in zip((0, 4), face[5])))[:3]]


def pick(picture, u, v):
    w, h, pixels = picture
    return pixels[min(h - 1, int(v * h)) * w + min(w - 1, int(u * w))]


def agree(rows, decal, turn="0", scale=1, shift=(0, 0), only=None):
    """Correlation of what the decal should change with what is seen; None if it should change too little"""
    shader, _, _, picture = decal["material"]
    w, h = (v * scale for v in decal["size"])
    a1, a2, b1, b2 = TURNS[turn]
    xs, ys = [], []
    for seen, samples in rows:
        bare, covered = [0] * 3, [0] * 3
        for a, b, face, light, colour in samples:
            base = [min(1, p * q) for p, q in zip(light, colour)]
            u, v = 0.5 + shift[0] + (a1 * a + a2 * b) / w, 0.5 + shift[1] - (b1 * a + b2 * b) / h
            over = base
            if 0 <= u < 1 and 0 <= v < 1 and only in (None, face):
                *c, alpha = pick(picture, u, v)
                if "modulate" in shader:  # materials.md, 10.5
                    over = [min(1, p * (2 * q / 255) ** 2.2) for p, q in zip(base, c)]
                else:
                    over = [(alpha / 255 * min(1, LINEAR[q] * r) ** (1 / 2.2) + (1 - alpha / 255) * p ** (1 / 2.2)) ** 2.2 for p, q, r in zip(base, c, light)]
            bare, covered = [p + q for p, q in zip(bare, base)], [p + q for p, q in zip(covered, over)]
        for k in range(3):
            if bare[k] > 0.01 and LINEAR[seen[k]] > 0.0005:
                xs.append(math.log(max(covered[k], 0.002) / bare[k]))
                ys.append(math.log(LINEAR[seen[k]] * len(samples) / bare[k]))
    if len(xs) < 24 or statistics.pvariance(xs) < 2e-3 or statistics.pvariance(ys) < 1e-9:
        return None
    return statistics.correlation(xs, ys)


def study(game, materials, name):
    """Views of every surface whose plane passes near a decal"""
    m = Map(game, "maps/%s.bsp" % name)
    walls, seen, opened = Walls(m), pictures(m), {}
    packed = {clean(n): bytes(m.data[at : at + size]) for n, (_, _, _, size, at) in m.packed().items() if n.endswith(".vmt")}
    for number, e in enumerate(e for e in m.entities() if e.get("classname") == "infodecal"):
        material, p = materials.load(clean(e["texture"]), packed), [float(v) for v in e["origin"].split()]
        if material is None or "targetname" in e:
            continue
        size = [v * float(material[1].get("$decalscale") or 1) for v in material[2]]
        planes = collections.defaultdict(list)
        for f in walls.near(p, max(size) + 9):
            h = dot(f[1], p) - f[1][3]
            if abs(h) < 9:
                planes[tuple(round(v, 3) for v in f[1][:3]), round(h, 2)].append((f, h))
        for faces in planes.values():
            f, h = faces[0]
            n = f[1][:3]
            foot, faces = [a - h * b for a, b in zip(p, n)], [x[0] for x in faces]
            shapes = [flat(f, foot, *axes(n)) for f in faces]
            inside = [all(min(c[k] for c in s) < 0.4 * size[k] and max(c[k] for c in s) > -0.4 * size[k] for k in (0, 1)) for s in shapes]
            if not any(inside):
                continue
            eyes = []
            for place, (side, data) in seen.items():
                eye = [float(v) for v in place.split("_")]
                far, up = math.dist(eye, foot), dot(n, [a - b for a, b in zip(eye, foot)])
                if up > 4 and up / far > 0.2:
                    eyes.append((min(size) / far * side / 2 * math.sqrt(up / far), place, eye, side, data))
            for pixels, place, eye, side, data in sorted(eyes, reverse=True)[:1]:
                if pixels < 5:
                    continue
                if place not in opened:
                    opened[place] = list(sides(side, data))
                rows = look(m, walls, materials, packed, eye, side, opened[place], foot, n, faces, 0.75 * max(size))
                if len(rows) >= 8:
                    own = next((f[0] for f, s in zip(faces, shapes) if holds(s, 0, 0)), None)
                    rows = rows[:: len(rows) // 200 + 1]  # enough for a correlation
                    yield dict(key=(name, number, n, round(h, 2)), h=h, n=n, own=own, rows=rows, material=material, size=size)


def vote(title, views, rules):
    """One vote for each surface; a surface counts if every rule can be judged"""
    marks = collections.defaultdict(list)
    for v in views:
        found = [agree(v["rows"], v, **rule(v)) for rule in rules.values()]
        if None not in found:
            marks[v["key"]].append(found)
    marks = [[statistics.mean(x) for x in zip(*v)] for v in marks.values()]
    print("%s: %d" % (title, len(marks)))
    for k, rule in enumerate(rules if marks else ()):
        print("   %-24s %.2f, best at %d" % (rule, statistics.mean(x[k] for x in marks), sum(max(x) == x[k] for x in marks)))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    game = Game(sys.argv[1])
    materials = Materials(game)
    views = [v for name in sys.argv[2:] or MAPS for v in study(game, materials, name)]
    plain = [v for v in views if abs(v["h"]) < 0.1 and v["own"] is not None]
    for title, kind in ("walls", lambda z: abs(z) < 0.01), ("floors", lambda z: z > 0.99), ("ceilings", lambda z: z < -0.99):
        vote(title + ", turn", [v for v in plain if kind(v["n"][2])], {t: lambda v, t=t: dict(turn=t) for t in TURNS})
    vote("size against texture x $decalscale", plain, {"x %.2f" % s: lambda v, s=s: dict(scale=s) for s in (0.5, 0.8, 1, 1.25, 2)})
    vote("where the point is in the picture", plain, {"%.1f %.1f" % (0.5 + s, 0.5 + t): lambda v, s=s, t=t: dict(shift=(s, t)) for s, t in ((0, 0), (0.5, 0.5), (-0.5, -0.5), (0.1, 0), (0, 0.1))})
    vote("neighbours in the same plane", [v for v in plain if 0.2 < sum(x[2] == v["own"] for r in v["rows"] for x in r[1]) / 5 / len(v["rows"]) < 0.8],
         {"carry it too": lambda v: {}, "only the surface itself": lambda v: dict(only=v["own"])})
    print("distance from the point to the plane: surfaces, correlation, how many above 0.3")
    marks = collections.defaultdict(list)
    for v in views:
        found = agree(v["rows"], v)
        if found is not None:
            marks[v["key"]].append((abs(v["h"]), found))
    for low, high in (0, 0.1), (0.1, 1), (1, 2), (2, 3), (3, 3.995), (3.995, 4.005), (4.005, 6), (6, 9):
        x = [statistics.mean(c for _, c in v) for v in marks.values() if low <= v[0][0] < high]
        if x:
            print("   %.3f to %.3f: %d, %.2f, %d" % (low, high, len(x), statistics.mean(x), sum(c > 0.3 for c in x)))
