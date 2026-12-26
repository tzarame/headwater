"""Water of a map for a walking player: how deep, and how high the edges are where one can get out. See docs/behaviour/movement.md, section 13. Holds no game data.

python3 -P tools/map-study/waters.py "<folder that holds hl2>" d1_canals_01a [more maps]      1 to 6 seconds a map
python3 -P tools/map-study/waters.py "<folder that holds hl2>" d1_canals_01a -5056,9000       only the edges near this place

Still walls, static models, brushes with solidity and clips for the player are there; props, doors and people are not. A cell is 16 units.
"""
import collections
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "physics-study")]
from bodies import Scene  # noqa: E402
from check_maps import Entity  # noqa: E402
from gamefiles import Game, Map  # noqa: E402

CELL, ITEMS = 16, 128
ROOM = 36  # free height a crouched player needs
REACH = 100  # edges higher than this above the water are walls


class Columns:
    """Free spaces of a column of the map: (floor, ceiling, top of the water in it or None); tilts: how much the floor looks up, 1 level, 0 a wall.
    half: half the width of a square body that stands in the middle of the column"""

    half = 0

    def __init__(self, game, name):
        self.m = m = Map(game, "maps/%s.bsp" % name)
        text = m.data[m.lumps[0][0] : sum(m.lumps[0][:2])].decode("latin1")
        self.entities = [Entity(t) for t in re.findall(r"\{(.*?)\n\}", text, re.S)]
        self.scene = s = Scene(game, m, [e for e in self.entities if e.kind in ("func_wall", "func_brush")], {})
        self.shapes, self.under, self.known, self.tilts, self.wet = [], collections.defaultdict(list), {}, {}, []
        for b in s.brushes_of(0):
            contents = s.brushes[b][2]
            if contents & 0x30:
                self.wet.append(self.brush(b, "water"))
            elif contents & 0x10000 and not contents & 1:
                self.brush(b, "solid")
        for *_, t in s.still.all:
            if t.kind == "brush":
                self.brush(t.number, "solid")
            else:
                for b in t.bodies:
                    planes = [(*n, max(sum(n[i] * p[i] for i in range(3)) for p in b.points)) for n in b.normals]
                    self.add(b.low, b.high, planes, "shell" if t.kind == "ground" and b.top[2] > 0 else "solid", t)

    def brush(self, number, kind):
        s, low, high, planes = self.scene, [-1e9] * 3, [1e9] * 3, []
        first, count, _ = s.brushes[number]
        for side in s.sides[first : first + count]:
            p = s.planes[side[0]]
            planes.append(p)
            for k in range(3):
                if p[k] > 0.9999:
                    high[k] = p[3]
                elif p[k] < -0.9999:
                    low[k] = -p[3]
        self.add(low, high, planes, kind)
        return low, high

    def add(self, low, high, planes, kind, thing=None):
        for x in range(int(low[0] // ITEMS), int(high[0] // ITEMS) + 1):
            for y in range(int(low[1] // ITEMS), int(high[1] // ITEMS) + 1):
                self.under[x, y].append(len(self.shapes))
        self.shapes.append((planes, kind, thing))

    def toll(self, cell, number):
        """what a unit of way costs more in this space"""
        return 0

    def cuts(self, cell):
        """(bottom, top, kind, how much the top looks up, thing) of everything solid or wet in a column"""
        x, y = cell[0] * CELL + CELL / 2 + 0.13, cell[1] * CELL + CELL / 2 + 0.17
        for k in self.under.get((int(x // ITEMS), int(y // ITEMS)), ()):
            planes, kind, thing = self.shapes[k]
            low, high, tilt = -1e9, 1e9, 1.0
            for a, b, c, d in planes:
                rest = d - a * x - b * y + (self.half * (abs(a) + abs(b)) if self.half and kind != "water" else 0)
                if c > 1e-6:
                    high, tilt = min((high, tilt), (rest / c, c))
                elif c < -1e-6:
                    low = max(low, rest / c)
                elif rest < 0:
                    high = -2e9
                    break
            if high - low > 0.01:
                yield low, high, kind, tilt, thing

    def spaces(self, cell):
        if cell in self.known:
            return self.known[cell]
        found, water = [], []
        for low, high, kind, tilt, _ in self.cuts(cell):
            (water if kind == "water" else found).append((low, high, kind == "shell", tilt))
        out, top, ground, floor_tilt = [], None, False, 1.0
        for low, high, shell, tilt in sorted(found):
            if top is not None and low - top >= ROOM and (ground or not shell):
                wet = top
                for bottom, h, *_ in sorted(water):  # water that hangs above the floor is in a tank that is not in the columns
                    wet = max(wet, h) if bottom < min(low, wet + 1) else wet
                out.append((top, low, wet if wet > top + 1 else None))
                self.tilts[cell, top] = floor_tilt
            if top is None or high > top:
                top, ground, floor_tilt = high, shell, tilt
        self.known[cell] = out
        return out


def beside(cell):
    x, y = cell
    return (x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)


def pools(c):
    """[(top of the water, {cell: depth}, {edge cell: height above the water})], open water only"""
    open_water = {}
    for low, high in c.wet:
        for x in range(int(low[0] // CELL), int(high[0] // CELL) + 1):
            for y in range(int(low[1] // CELL), int(high[1] // CELL) + 1):
                for floor, ceiling, top in c.spaces((x, y)):
                    if top is not None and ceiling - top >= ROOM:
                        open_water[x, y, round(top)] = top - floor
    out = []
    while open_water:
        start = next(iter(open_water))
        top, todo, cells, edges = start[2], [start], {start[:2]: open_water.pop(start)}, {}
        while todo:
            x, y, _ = todo.pop()
            for n in beside((x, y)):
                if (*n, top) in open_water:
                    cells[n] = open_water.pop((*n, top))
                    todo.append((*n, top))
                elif n not in cells:
                    dry = [f - top for f, ceiling, water in c.spaces(n) if (water is None or water <= f) and -1 <= f - top <= REACH and ceiling - f >= ROOM]
                    if dry:
                        edges[n] = min(dry)
        out.append((top, cells, edges))
    return sorted(out, key=lambda p: -len(p[1]))


def around(c, place):
    for top, cells, edges in pools(c):
        close = sorted((h, x * CELL + 8, y * CELL + 8, max((cells.get(n, 0) for n in beside((x, y))), default=0)) for (x, y), h in edges.items() if abs(x * CELL - place[0]) < 200 and abs(y * CELL - place[1]) < 200)
        if close:
            print("  water at %d; edges (height, place, depth in front): %s" % (top, ["%d (%d, %d) %d" % e for e in close[:: max(1, len(close) // 12)]]))


def report(game, name, place=None):
    c = Columns(game, name)
    print(name)
    if place:
        return around(c, place)
    ladders = [sorted(([float(v) for v in e.keys[k].split()] for k in ("point0", "point1")), key=lambda p: p[2]) for e in c.entities if e.kind == "func_useableladder"]
    shallow_ones = 0
    for top, cells, edges in pools(c):
        if len(cells) < 16 or max(cells.values()) <= 36:  # shallow: a player walks
            shallow_ones += 1
            continue
        xs, ys, depth = [x * CELL for x, _ in cells], [y * CELL for _, y in cells], sorted(cells.values())
        print("  water at %d, x %d to %d, y %d to %d, %d cells, depth: middle %d, most %d" % (top, min(xs), max(xs) + CELL, min(ys), max(ys) + CELL, len(cells), depth[len(depth) // 2], depth[-1]))
        shallow = sum(d <= 36 for d in depth)
        heights = collections.Counter(0 if h <= 1 else int(-(-h // 8) * 8) for h in edges.values())
        print("    cells not deeper than 36: %d; edge cells by height above the water, rounded up to 8: %s" % (shallow, dict(sorted(heights.items()))))
        groups = {}
        for (x, y), h in sorted(edges.items(), key=lambda e: e[1]):
            groups.setdefault((x // 8, y // 8), (h, x * CELL + 8, y * CELL + 8, max((cells.get(n, 0) for n in beside((x, y))), default=0)))
        print("    lowest edges (height, place, depth in front):", ["%d (%d, %d) %d" % g for g in sorted(groups.values())[:6]])
        near = [(low, high) for low, high in ladders if low[2] <= top + 8 and high[2] > top and min(abs(low[0] - x) + abs(low[1] - y) for x, y in zip(xs, ys)) < 96]
        for low, high in near:
            print("    ladder (%d, %d) from %d to %d above the water" % (*low[:2], low[2] - top, high[2] - top))
    print("  pools not deeper than 36 or smaller than 16 cells: %d" % shallow_ones)


def self_check():
    c = Columns.__new__(Columns)
    c.known, c.tilts, c.shapes, c.under, c.wet = {}, {}, [], collections.defaultdict(list), [((0, 0, 0), (63, 63, 40))]
    box = lambda *b: [(1, 0, 0, b[3]), (-1, 0, 0, -b[0]), (0, 1, 0, b[4]), (0, -1, 0, -b[1]), (0, 0, 1, b[5]), (0, 0, -1, -b[2])]
    for b, kind in (((-64, -64, -8, 128, 128, 0), "solid"), ((-64, -64, 200, 128, 128, 208), "solid"), ((64, 0, 0, 80, 64, 52), "solid"), ((0, 0, 0, 64, 64, 40), "water")):
        c.add(b[:3], b[3:], box(*b), kind)
    ((top, cells, edges),) = pools(c)
    assert top == 40 and len(cells) == 16 and set(cells.values()) == {40} and set(edges.values()) == {12}


if __name__ == "__main__":
    self_check()
    g = Game(sys.argv[1])
    wanted = sys.argv[2:]
    for i, n in enumerate(wanted):
        if "," not in n:
            place = [float(v) for v in wanted[i + 1].split(",")] if i + 1 < len(wanted) and "," in wanted[i + 1] else None
            report(g, n, place)
