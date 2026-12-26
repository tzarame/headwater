"""The way of a player on foot between places of a map, and the way under water. See docs/behaviour/movement.md, section 13. Holds no game data.

python3 -P tools/map-study/onfoot.py "<folder that holds hl2>" walk d1_canals_05 x,y,z x,y,z [more places]     3 to 7 seconds a leg
python3 -P tools/map-study/onfoot.py "<folder that holds hl2>" dive d1_canals_03 x,y,z                          a second

walk: least harm first, then the shortest. Columns of 16 units: a body as wide as a player is not checked, so a found way still needs a look, and a way
that is not found is not proof of a wall. Leaps over gaps are running jumps in eight directions; falls of any depth are allowed and told. Frozen props and brushes that break are
there; props that move or come off in the hand (bit 64), doors and people are not: narrow.py walks a body as wide as a player among them. A space between a
brush or a model and a roof of ground is not seen (the beams in the cave of d1_town_04).
dive: from a place in the water to the nearest places with air, for a crouched swimmer, in steps of 16.
"""
import collections
import heapq
import itertools
import math
import os
import struct
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
from waters import CELL, ROOM, Columns, Game, Map, Scene, beside  # noqa: E402

JUMP, OUT, DEEP = 40, 64, 40  # jump height, edge a swimmer gets over, water in which one swims
RUN, FALL = 300, 700  # speed of a run and gravity for leaps over gaps: placeholders of the engine, crates/movement
HARM = {"262144": 100, "256": 1000}  # price of a unit of way: slime, current


class Fences(Columns):
    """fences and thin walls slip between the columns: make them as wide as a column, half to each side; a player is 32 wide and would not pass either"""

    def add(self, low, high, planes, kind, thing=None):
        wide = []
        for x, y, z, d in planes:
            back = [e for a, b, _, e in planes if x * a + y * b < -0.999] if kind == "solid" and abs(z) < 0.1 else []
            wide.append((x, y, z, d + max(0, CELL + 1 - d - max(back)) / 2 if back else d))
        room = CELL if wide != list(planes) else 0
        super().add([v - room for v in low], [v + room for v in high], wide, kind, thing)


def columns(game, name):
    c = Fences(game, name)
    things = [e for e in c.entities if e.kind == "func_breakable" or e.kind == "prop_physics" and int(e.keys.get("spawnflags") or 0) & 72 == 8]
    extra = Scene(game, c.m, things, {})
    for t in extra.moving + [t for *_, t in extra.still.all if t.kind == "func_breakable"]:
        for b in t.bodies:
            c.add(b.low, b.high, [(*n, max(sum(n[i] * p[i] for i in range(3)) for p in b.points)) for n in b.normals], "solid", t)
    return harms_and_ladders(c)


def harms_and_ladders(c):
    c.harm = []
    for e in c.entities:
        if e.kind == "trigger_hurt" and e.keys.get("startdisabled") != "1" and e.keys.get("damagetype") in HARM:
            box = struct.unpack_from("<6f", c.m.data, c.m.lumps[14][0] + 48 * int(e.keys["model"][1:]))
            at = [float(v) for v in e.keys.get("origin", "0 0 0").split()] * 2
            c.harm.append(([a + b for a, b in zip(box, at)], e.keys["damagetype"]))
    c.ladders = []
    offs = [[float(v) for v in e.keys["origin"].split()] for e in c.entities if e.kind == "info_ladder_dismount"]
    ends = {e.name: e for e in c.entities if e.kind == "func_ladderendpoint"}
    pairs = [[[float(v) for v in e.keys[k].split()] for k in ("point0", "point1")] for e in c.entities if e.kind == "func_useableladder"]
    pairs += [[e.point(), ends[e.keys["target"].lower()].point()] for e in ends.values() if e.keys.get("target", "").lower() in ends]  # each is there twice
    for a, b in (sorted(p, key=lambda p: p[2]) for p in pairs):
        c.ladders.append((a, b, [a, b] + [x for x in offs if math.dist(x[:2], a[:2]) < 110 and a[2] - 60 <= x[2] <= b[2] + 90]))
    return c


def middle(cell):
    return cell[0] * CELL + CELL / 2, cell[1] * CELL + CELL / 2


def stand(space):
    """height of the feet: the floor, or the surface where one swims"""
    floor, ceiling, water = space
    return min(water, ceiling) if water is not None and water - floor > DEEP else floor


def harm(c, cell, feet):
    x, y = middle(cell)
    return max((HARM[kind] for b, kind in c.harm if b[0] <= x <= b[3] and b[1] <= y <= b[4] and feet < b[5] - 1 and feet + ROOM > b[2]), default=0)


def place(c, p):
    cell = int(p[0] // CELL), int(p[1] // CELL)
    return cell, min(range(len(c.spaces(cell))), key=lambda i: abs(stand(c.spaces(cell)[i]) - p[2]))


def slides(c, cell, floor):
    """is the floor steeper than 45 degrees here"""
    return c.tilts.get((cell, floor), 1) < 0.7071


def moves(c, cell, i):
    floor, ceiling, water = here = c.spaces(cell)[i]
    feet, x, y = stand(here), *middle(cell)
    reach = feet + OUT if feet > floor else feet + JUMP
    steep = feet == floor and slides(c, cell, floor)
    for n in beside(cell):
        for j, s in enumerate(c.spaces(n)):
            if min(ceiling, s[1]) - max(floor, s[0]) >= ROOM and s[0] <= (feet if steep else reach):
                yield n, j, CELL, ""
    for low, high, offs in c.ladders:
        if math.dist((x, y), low[:2]) < 44 and feet < high[2] + 40 and reach > low[2]:
            for p in offs:
                n = int(p[0] // CELL), int(p[1] // CELL)
                for j, s in enumerate(c.spaces(n)):
                    if s[0] - 30 <= p[2] <= s[1] and p[2] - stand(s) < 60:
                        yield n, j, abs(p[2] - feet), "ladder"


def leaps(c, cell, i):
    """landing places of running jumps over an edge: eight directions, the body is a column as everywhere here"""
    here, (x, y) = c.spaces(cell)[i], middle(cell)
    feet = stand(here)
    if feet > here[0]:
        return
    for a in range(8):
        dx, dy = round(math.cos(a * math.pi / 4), 3), round(math.sin(a * math.pi / 4), 3)
        n = cell[0] + round(dx), cell[1] + round(dy)
        if any(-60 < stand(s) - feet <= JUMP for s in c.spaces(n)):
            continue
        last = None
        for k in range(1, 200):
            t = 8 * k / RUN
            z, m = feet + math.sqrt(2 * FALL * JUMP) * t - FALL * t * t / 2, (int((x + dx * 8 * k) // CELL), int((y + dy * 8 * k) // CELL))
            j = next((j for j, s in enumerate(c.spaces(m)) if s[0] - 24 <= z and z + ROOM <= s[1]), None)
            if j is None or z <= stand(c.spaces(m)[j]) + 1 and m != cell:  # a wall in the way: down along it
                if j is not None or last:
                    yield *(last if j is None else (m, j)), 8 * k, "leap over %d" % (8 * k)
                break
            last = (m, j) if m != cell else None


def walk(c, start, goal):
    """[(cell, number of the space, how)] or None"""
    first, last = place(c, start), place(c, goal)
    left = lambda cell: CELL * math.dist(cell, last[0])  # the way that is left at least
    price, came, todo, count = {first: 0}, {first: (None, "")}, [(left(first[0]), 0, 0, first)], 0
    while todo:
        _, _, so_far, k = heapq.heappop(todo)
        if k == last:
            way = []
            while k:
                way.append((*k, came[k][1]))
                k = came[k][0]
            return way[::-1]
        if so_far > price[k]:
            continue
        for n, j, length, how in itertools.chain(moves(c, *k), leaps(c, *k)):
            new = so_far + length * (1 + harm(c, n, stand(c.spaces(n)[j])) + c.toll(n, j))
            if new < price.get((n, j), 1e18):
                count += 1
                price[n, j], came[n, j] = new, (k, how)
                heapq.heappush(todo, (new + left(n), count, new, (n, j)))


def tell(c, way):
    hurt, last, swims, since = {}, None, False, 0
    for cell, i, how in way:
        s, (x, y) = c.spaces(cell)[i], middle(cell)
        feet, swim, words = stand(s), stand(s) > s[0], []
        price = harm(c, cell, feet)
        if last is not None:
            hurt[price] = hurt.get(price, 0) + CELL
            rise = feet - last
            words += ["%s from %d" % (how, last)] * bool(how) + ["up %d" % rise] * (rise > 20 and not how) + ["down %d" % -rise] * (rise < -60 and not how)
        words += ["swims, %d deep" % (feet - s[0])] * (swim and not swims) + ["out of the water"] * (swims and not swim)
        since += 1
        if words or last is None or since >= 16 or (cell, i, how) == way[-1]:
            print("    (%d, %d, %d) %s" % (x, y, feet, ", ".join(words)))
            since = 0
        last, swims = feet, swim
    print("    %d units, of them in slime %d, under current %d" % (sum(hurt.values()), hurt.get(HARM["262144"], 0), hurt.get(HARM["256"], 0)))


def dive(contents, start, step=16.0, most=400000):
    """[(length, place with air above)], the nearest first, at least 300 apart"""
    known = {}

    def at(k):
        if k not in known:
            known[k] = contents([start[i] + step * k[i] for i in range(3)])
        return known[k]

    around = [(a, b, e) for a in (-1, 0, 1) for b in (-1, 0, 1) for e in (-1, 0, 1) if a or b or e]
    corners = [d for d in around if all(d)]
    best, todo, out = {(0, 0, 0): 0}, [(0, (0, 0, 0))], []
    while todo and len(best) < most and len(out) < 6:
        so_far, k = heapq.heappop(todo)
        if so_far > best[k]:
            continue
        if not at((k[0], k[1], k[2] + 2)) & 0x31:
            p = [start[i] + step * k[i] for i in range(3)]
            if all(math.dist(p, q) > 300 for _, q in out):
                out.append((so_far, p))
            continue
        for d in around:
            n = k[0] + d[0], k[1] + d[1], k[2] + d[2]
            length = so_far + step * math.sqrt(d[0] ** 2 + d[1] ** 2 + d[2] ** 2)
            if length < best.get(n, 1e18) and at(n) & 0x30 and not any(at((n[0] + a, n[1] + b, n[2] + e)) & 0x10009 for a, b, e in corners):
                best[n] = length
                heapq.heappush(todo, (length, n))
    return out


def self_check():
    # a corridor 64 x 64 under water, 320 long, air only at x < 0 and x > 320
    inside = lambda p: abs(p[1]) < 40 and 0 < p[2] < 80
    found = dive(lambda p: 1 if not inside(p) and 0 <= p[0] <= 320 else 0x20 if p[2] < 80 else 0, (160.0, 0.0, 40.0), most=3000)
    assert [round(p[0]) for _, p in found[:2]] == [-16, 336] and all(160 < length < 260 for length, _ in found[:2]), found
    # a step of 40 is walked over, one of 48 is not, but a swimmer gets out over 64
    c = Columns.__new__(Columns)
    c.harm, c.ladders = [], []
    for first, second, passes in (((0, 200, None), (40, 200, None), True), ((0, 200, None), (48, 200, None), False), ((0, 190, 100), (164, 260, None), False), ((0, 260, 100), (164, 260, None), True)):
        c.known, c.tilts = {(x, y): [] for x in range(-1, 4) for y in range(-1, 2)}, {}
        c.known[0, 0], c.known[1, 0] = [first], [second]
        assert bool(walk(c, (8, 8, stand(first)), (24, 8, stand(second)))) == passes, (first, second)
    # a fence 4 wide becomes as wide as a column; a gap of 96 is leapt, one of 800 is not; a slope of 60 degrees slides, steps do not
    c = Fences.__new__(Fences)
    c.shapes, c.under, c.known, c.tilts, c.wet = [], collections.defaultdict(list), {}, {}, []
    c.add((0, 0, 0), (4, 200, 100), [(1, 0, 0, 4), (-1, 0, 0, 0), (0, 1, 0, 200), (0, -1, 0, 0), (0, 0, 1, 100), (0, 0, -1, 0)], "solid")
    assert sum(p[3] for p in c.shapes[0][0][:2]) == CELL + 1
    for gap, crossed in ((6, True), (50, False)):
        c.spaces = lambda cell: [(-5000 if 0 <= cell[0] < gap else 0, 9000, None)]
        assert any(m[0] >= gap and stand(c.spaces(m)[j]) == 0 for m, j, _, _ in leaps(c, (-1, 0), 0)) == crossed
    del c.spaces
    for k, (x, z) in enumerate(((-0.6, 0.8), (-0.8, 0.6), (0.0, 1.0))):  # up to 37 degrees, 53 degrees, level
        a = 1000 * (k + 1)
        c.add((a, 0, -300), (a + 100, 100, 100), [(x, 0, z, x * a), (1, 0, 0, a + 100), (-1, 0, 0, -a), (0, 1, 0, 100), (0, -1, 0, 0), (0, 0, -1, 300)], "ground")
        c.add((a, 0, 900), (a + 100, 100, 950), [(0, 0, -1, -900), (0, 0, 1, 950), (1, 0, 0, a + 100), (-1, 0, 0, -a), (0, 1, 0, 100), (0, -1, 0, 0)], "ground")
        cell = (a + 50) // CELL, 50 // CELL
        assert slides(c, cell, c.spaces(cell)[0][0]) == (k == 1)


if __name__ == "__main__":
    self_check()
    game, what, name = Game(sys.argv[1]), sys.argv[2], sys.argv[3]
    places = [tuple(float(v) for v in a.split(",")) for a in sys.argv[4:]]
    if what == "dive":
        m = Map(game, "maps/%s.bsp" % name)
        for length, p in dive(lambda p: struct.unpack_from("<i", m.data, m.lumps[10][0] + 32 * m.leaf(p)[0])[0], places[0]):
            print("air at (%d, %d, %d) after %d units" % (*p, length))
    else:
        c = columns(game, name)
        for a, b in zip(places, places[1:]):
            print("%s: (%d, %d, %d) to (%d, %d, %d)" % (name, *a, *b))
            way = walk(c, a, b)
            tell(c, way) if way else print("    no way found")
