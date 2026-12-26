"""Convex bodies of the things of a map where the map puts them, and how deep they cut into each other.

Written from docs/behaviour/map-physics.md, docs/formats/models.md and docs/formats/bsp-v20.md. Holds no game data.
"""
import collections
import math
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.join(HERE, "..", "model-study"), os.path.join(HERE, "..", "map-study")]
from anim import Skeleton, matrices  # noqa: E402
from gamefiles import clean  # noqa: E402
from model import read_phy, read_solid  # noqa: E402

U = struct.unpack_from
SOLID = 0x0200400B  # contents of the ordinary solid of the world, as lump 29 itself lists them
GROUND = 16.0  # thickness given to displacements
CELL = 128.0
PASSABLE = ("trigger_", "func_illusionary", "func_areaportal", "func_occluder", "func_dust", "func_smokevolume", "func_precipitation", "func_lod",
            "func_water", "func_clip_vphysics", "func_ladder", "func_useableladder", "func_vehicleclip", "func_combine_ball_spawner",
            "func_nogrenades", "env_", "npc_", "info_")


def blocks(text):
    """[(name, keys)] of the text of a PHY file or of lump 29"""
    return [(name.lower(), {k.lower(): v for k, v in re.findall(r'"([^"]*)"\s+"([^"]*)"', body)}) for name, body in re.findall(r"(\w+)\s*\{(.*?)\}", text, re.S)]


def solids(text):
    return [keys for name, keys in blocks(text) if name == "solid"]


def brush_bodies(m):
    """Lump 29: number of the brush model -> (places of its bodies in the file, text)"""
    d, (at, length) = m.data, m.lumps[29][:2]
    end, out = at + length, {}
    while True:
        number, size, text, count = U("<4i", d, at)
        at += 16
        if number == -1:
            assert size == -1 and text == count == 0 and at == end
            return out
        bodies, p = [], at
        for _ in range(count):
            bodies.append((p + 4, p + 4 + U("<i", d, p)[0]))
            p = bodies[-1][1]
        assert p == at + size and number not in out and d[p + text - 1] == 0
        out[number] = bodies, bytes(d[p : p + text]).rstrip(b"\0").decode("latin1")
        at = p + text


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]


def sub(a, b):
    return a[0] - b[0], a[1] - b[1], a[2] - b[2]


def unit(v):
    size = math.sqrt(dot(v, v))
    return (v[0] / size, v[1] / size, v[2] / size) if size > 1e-9 else None


def turn(angles):
    """models.md, section 5"""
    a, b, c = (math.radians(float(v)) for v in angles)
    sa, ca, sb, cb, sc, cc = math.sin(a), math.cos(a), math.sin(b), math.cos(b), math.sin(c), math.cos(c)
    return ((ca * cb, sc * sa * cb - cc * sb, cc * sa * cb + sc * sb), (ca * sb, sc * sa * sb + cc * cb, cc * sa * sb - sc * cb), (-sa, sc * ca, cc * ca))


class Body:
    """points, outward normals and directions of edges; `top` is the only side that counts for a piece of ground"""

    def __init__(self, points, normals, edges, top=None):
        self.points, self.normals, self.edges, self.top = points, normals, edges, top
        self.low = [min(p[i] for p in points) for i in range(3)]
        self.high = [max(p[i] for p in points) for i in range(3)]

    def moved(self, rows, place):
        def f(p):
            return dot(rows[0], p), dot(rows[1], p), dot(rows[2], p)

        return Body([(x + place[0], y + place[1], z + place[2]) for x, y, z in map(f, self.points)], [f(n) for n in self.normals], [f(e) for e in self.edges])


def distinct(directions, both_ways):
    out = []
    for a in directions:
        if a and not any((c := dot(a, b)) > 0.9999 or (both_ways and c < -0.9999) for b in out):
            out.append(a)
    return out


def from_triangles(piece):
    points, corners = piece
    normals, edges = [], []
    for a, b, c in corners:
        a, b, c = points[a], points[b], points[c]
        normals.append(unit(cross(sub(b, a), sub(c, b))))
        edges += [unit(sub(b, a)), unit(sub(c, b)), unit(sub(a, c))]
    return Body(list(points.values()), distinct(normals, False), distinct(edges, True))


def from_planes(planes):
    """A brush. None if the planes close nothing."""
    points, n = [], len(planes)
    for i in range(n):
        for j in range(i + 1, n):
            line = cross(planes[i], planes[j])
            if dot(line, line) < 1e-6:
                continue
            for k in range(j + 1, n):
                a, b, c = planes[i], planes[j], planes[k]
                size = dot(line, c)
                if abs(size) < 1e-5:
                    continue
                x, y = cross(b, c), cross(c, a)
                p = tuple((a[3] * x[t] + b[3] * y[t] + c[3] * line[t]) / size for t in range(3))
                if all(dot(p, q) <= q[3] + 0.01 for q in planes) and not any(max(map(abs, sub(p, q))) < 0.01 for q in points):
                    points.append(p)
    if len(points) < 4:
        return None
    edges = []
    for i in range(n):
        for j in range(i + 1, n):
            on = [p for p in points if abs(dot(p, planes[i]) - planes[i][3]) < 0.03 and abs(dot(p, planes[j]) - planes[j][3]) < 0.03]
            if len(on) > 1:
                edges.append(unit(sub(on[0], on[1])))
    return Body(points, [p[:3] for p in planes], distinct(edges, True))


def cut(a, b, lift=0.0):
    """The shortest way out of b for a, which is first moved up by `lift`; 0 if they are apart. Tries every side and every pair of edges."""
    if a.top:
        a, b, lift = b, a, -lift
    best = math.inf
    for n in b.normals:
        way = max(dot(n, p) for p in b.points) - min(dot(n, p) for p in a.points) - lift * n[2]
        if way <= 1e-4:
            return 0
        if not b.top or n is b.top:
            best = min(best, way)
    for n in a.normals:
        way = max(dot(n, p) for p in a.points) - min(dot(n, p) for p in b.points) + lift * n[2]
        if way <= 1e-4:
            return 0
        if not b.top:
            best = min(best, way)
    if best > 0.1:
        for x in a.edges:
            for y in b.edges:
                n = unit(cross(x, y))
                if n:
                    pa, pb = [dot(n, p) + lift * n[2] for p in a.points], [dot(n, p) for p in b.points]
                    way = min(max(pb) - min(pa), max(pa) - min(pb))
                    if way <= 1e-4:
                        return 0
                    if not b.top:
                        best = min(best, way)
    return best


class Thing:
    def __init__(self, kind, number, bodies=None, make=None, entity=None):
        self.kind, self.number, self.made, self.make, self.entity = kind, number, bodies, make, entity

    @property
    def bodies(self):
        if self.made is None:
            self.made = self.make()
        return self.made

    def box(self):
        return [min(b.low[i] for b in self.bodies) for i in range(3)], [max(b.high[i] for b in self.bodies) for i in range(3)]


def deepest(a, b, lift=0.0):
    best = 0
    for x in a.bodies:
        for y in b.bodies:
            if all(x.low[i] + (lift if i == 2 else 0) < y.high[i] and x.high[i] + (lift if i == 2 else 0) > y.low[i] for i in range(3)):
                best = max(best, cut(x, y, lift))
    return best


class Grid:
    def __init__(self):
        self.cells, self.all = collections.defaultdict(list), []

    @staticmethod
    def under(low, high):
        for x in range(int(low[0] // CELL), int(high[0] // CELL) + 1):
            for y in range(int(low[1] // CELL), int(high[1] // CELL) + 1):
                yield x, y

    def add(self, low, high, item):
        for cell in self.under(low, high):
            self.cells[cell].append(len(self.all))
        self.all.append((low, high, item))

    def near(self, low, high):
        found = {k for cell in self.under(low, high) for k in self.cells.get(cell, ())}
        return [item for a, b, item in (self.all[k] for k in sorted(found)) if all(a[i] < high[i] and b[i] > low[i] for i in range(3))]


class Scene:
    """`still`: a grid of what cannot move at the start; `moving`: props, brushes with physics and ragdolls"""

    def __init__(self, game, m, entities, models):
        self.game, self.m, self.models, self.still, self.moving = game, m, models, Grid(), []
        d = m.data
        self.planes = [p[:4] for p in struct.iter_unpack("<4fi", self.lump(1))]
        self.sides = list(struct.iter_unpack("<HhhBB", self.lump(19)))
        self.brushes = list(struct.iter_unpack("<3i", self.lump(18)))
        self.leaf_brushes = struct.unpack("<%dH" % (m.lumps[17][1] // 2), self.lump(17))
        for number in self.brushes_of(0):
            self.add_brush(number)
        self.add_ground()
        for i, p in enumerate(m.props):
            shape = self.model(p["model"]) if p["solid"] == 6 else None
            if shape:
                rows = turn(p["angles"])
                self.add_still(Thing("prop_static", i, [b.moved(rows, p["origin"]) for b in shape]))
        self.collision = brush_bodies(m)
        for i, e in enumerate(entities):
            shape = self.shape(e)
            if shape:
                rows, place = turn(e.keys.get("angles", "0 0 0").split()), [float(v) for v in e.keys.get("origin", "0 0 0").split()]
                t = Thing(e.kind, i, [b.moved(rows, place) for b in shape], entity=e)
                if e.kind in ("prop_physics", "prop_physics_override", "func_physbox", "prop_ragdoll"):
                    self.moving.append(t)
                else:
                    self.add_still(t)
        assert d is m.data

    def lump(self, number):
        start, length = self.m.lumps[number][:2]
        return self.m.data[start : start + length]

    def add_still(self, thing):
        self.still.add(*thing.box(), thing)

    def shape(self, e):
        """bodies in the space of the entity, None if nothing stops at it"""
        model = e.keys.get("model", "")
        if not model or e.kind.startswith(PASSABLE):
            return None
        if model[0] == "*":
            number = int(model[1:])
            solidity = e.keys.get("solidity", "0")
            if e.kind == "func_brush" and (solidity == "1" or solidity != "2" and e.keys.get("startdisabled") == "1"):
                return None
            if number not in self.collision or not any(self.brushes[b][2] & SOLID for b in self.brushes_of(number)):
                return None  # clips for the player or for people
            return [from_triangles(p) for a, b in self.collision[number][0] for p in read_solid(self.m.data, a, b)]
        if not e.kind.startswith(("prop_physics", "prop_dynamic", "prop_door", "prop_ragdoll")) or e.keys.get("solid") == "0" or e.keys.get("angleoverride"):
            return None
        return self.model(model)

    def model(self, path):
        path = clean(path)
        if path not in self.models:
            data = self.game.read(path[:-4] + ".phy")
            phy = read_phy(data) if data else None
            if not phy or len(phy["solids"]) == 1:
                self.models[path] = [from_triangles(p) for p in phy["pieces"]] if phy else None
            else:  # every body in the space of its bone, animation.md, section 8
                s = Skeleton(self.game, path)
                posed = matrices(s.bones, s.pose(s.animations[s.sequences[0]["animations"][0]], 0))
                bones = {b["name"].lower(): m for b, m in zip(s.bones, posed)}
                self.models[path] = []
                for pieces, keys in zip(phy["solids"], solids(phy["text"])):
                    m = bones[keys["name"].lower()]
                    self.models[path] += [from_triangles(p).moved([r[:3] for r in m], [r[3] for r in m]) for p in pieces]
        return self.models[path]

    def brushes_of(self, model):
        m, d = self.m, self.m.data
        size = 32 if m.version == 20 else 56
        todo, found = [U("<i", d, m.lumps[14][0] + 48 * model + 36)[0]], set()
        while todo:
            node = todo.pop()
            if node < 0:
                first, count = U("<2H", d, m.lumps[10][0] + size * (-1 - node) + 24)
                found.update(self.leaf_brushes[first : first + count])
            else:
                todo += U("<2i", d, m.lumps[5][0] + 32 * node + 4)
        return sorted(found)

    def add_brush(self, number):
        first, count, contents = self.brushes[number]
        if not contents & SOLID:
            return
        sides, low, high = self.sides[first : first + count], [None] * 3, [None] * 3
        for p in (self.planes[s[0]] for s in sides):
            for k in range(3):
                if p[k] > 0.9999:
                    high[k] = p[3]
                elif p[k] < -0.9999:
                    low[k] = -p[3]
        assert None not in low + high
        planes = [self.planes[s[0]] for s in sides if not s[3]]
        self.still.add(low, high, Thing("brush", number, make=lambda: [b for b in [from_planes(planes)] if b]))

    def add_ground(self):
        """bsp-v20.md, section 9.4"""
        m, d = self.m, self.m.data
        for number in range(m.lumps[26][1] // 176):
            at = m.lumps[26][0] + 176 * number
            start, first, power = U("<3f", d, at), U("<i", d, at + 12)[0], U("<i", d, at + 20)[0]
            if not U("<i", d, at + 32)[0] & SOLID:
                continue
            plane, side, _, edge, count = U("<HBBih", d, m.lumps[7][0] + 56 * U("<H", d, at + 36)[0])
            assert count == 4
            c = []
            for q in range(4):
                s = U("<i", d, m.lumps[13][0] + 4 * (edge + q))[0]
                c.append(U("<3f", d, m.lumps[3][0] + 12 * U("<2H", d, m.lumps[12][0] + 4 * abs(s))[s < 0]))
            r = min(range(4), key=lambda q: math.dist(c[q], start))
            c = c[r:] + c[:r]
            up = tuple(-v if side else v for v in self.planes[plane][:3])
            n, points = 2**power + 1, []
            for i in range(n * n):
                a, b = i // n / (n - 1), i % n / (n - 1)
                *way, size, _ = U("<5f", d, m.lumps[33][0] + 20 * (first + i))
                points.append(tuple((1 - b) * ((1 - a) * c[0][t] + a * c[1][t]) + b * ((1 - a) * c[3][t] + a * c[2][t]) + way[t] * size for t in range(3)))
            for r in range(n - 1):
                for q in range(n - 1):
                    k = r * n + q
                    halves = ((k, k + n, k + n + 1), (k, k + 1, k + n + 1)) if (r + q) % 2 == 0 else ((k, k + 1, k + n), (k + 1, k + n, k + n + 1))
                    for half in halves:
                        p = [points[i] for i in half]
                        low, high = [min(v[i] for v in p) - GROUND for i in range(3)], [max(v[i] for v in p) + GROUND for i in range(3)]
                        self.still.add(low, high, Thing("ground", number, make=lambda p=p, up=up: prism(p, up)))


def prism(p, up):
    n = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])))
    edges = [unit(sub(p[i], p[i - 1])) for i in range(3)]
    if not n or None in edges:
        return []
    if dot(n, up) < 0:
        n = tuple(-v for v in n)
    sides = []
    for i, e in enumerate(edges):
        s = unit(cross(e, n))
        sides.append(tuple(-v for v in s) if dot(s, sub(p[i - 2], p[i])) > 0 else s)
    return [Body(p + [tuple(v - GROUND * w for v, w in zip(q, n)) for q in p], [n, tuple(-v for v in n)] + sides, edges + [n], n)]
