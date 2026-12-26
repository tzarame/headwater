"""Where the buggy can drive into water, how deep it gets before the map ends the game, and whether its way needs water. docs/behaviour/vehicles.md, 15.9. Holds no game data.

python3 -P tools/vehicle-study/shallows.py "<folder that holds hl2>" 01 [03 04 05 07 09 10]      up to three minutes a map
python3 -P tools/vehicle-study/shallows.py "<folder that holds hl2>" roll      a second; how water slows it by the rule of map-physics.md, 2.9

The buggy is a square of 80 units that climbs at most 37 degrees and may fall; a cell is 32 units. It stops where the map loads a save, and in water deeper than its engine.
"""
import collections
import math
import os
import statistics
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("map-study", "model-study", "physics-study")]
import waters  # noqa: E402
from bodies import from_triangles  # noqa: E402
from gamefiles import Game  # noqa: E402
from model import read_phy  # noqa: E402

waters.CELL, waters.ROOM = 32, 64
CELL, CLIMB, ENGINE = 32, 24, 34      # the engine is 34 above the ground: vehicles.md, 15.3
WAYS = {      # from the tables of way-coast.md, 3
    "01": ((-9400, -8000, 750), (-12344, 660, 1500)), "03": ((-6912, -13700, 1032), (6656, 13320, 13)), "04": ((-9600, -432, 112), (3205, -1430, 18)),
    "05": ((9728, -12032, 1800), (2100, 5600, 1350)), "07": ((-8608, 5792, 1608), (1400, 6000, 1535)), "09": ((-6224, 4400, 512), (9900, 5256, -180)), "10": ((-4000, -3700, 1410), (4760, -230, 912))}


def volumes(c, wanted):
    """[planes] of the brushes of entities"""
    out = []
    for e in c.entities:
        if wanted(e):
            at = [float(v) for v in e.keys.get("origin", "0 0 0").split()]
            for b in c.scene.brushes_of(int(e.keys["model"][1:])):
                first, count, _ = c.scene.brushes[b]
                planes = [c.scene.planes[s[0]] for s in c.scene.sides[first : first + count]]
                out.append([(*p[:3], p[3] + sum(p[k] * at[k] for k in range(3))) for p in planes])
    return out


def holds(volume, x, y, low, high):
    """does the volume hold a part of a standing line"""
    for a, b, c, d in volume:
        rest = d - a * x - b * y
        if c > 1e-6:
            high = min(high, rest / c)
        elif c < -1e-6:
            low = max(low, rest / c)
        elif rest < 0:
            return False
    return high > low


def drive(c, ends, start, deepest):
    """{(cell, floor): (depth, does the game end there)} of all that is reached through water not deeper than `deepest`"""
    x, y = int(start[0] // CELL), int(start[1] // CELL)
    first = min(((abs(f - start[2]), (i, j), f) for i in range(x - 3, x + 4) for j in range(y - 3, y + 4) for f, _, _ in c.spaces((i, j))))
    todo, seen = collections.deque([(first[1], first[2], 0.0)]), {(first[1], first[2]): (0.0, False)}
    while todo:
        cell, floor, depth = todo.popleft()
        if depth > deepest or seen[cell, floor][1]:
            continue
        for n in waters.beside(cell):
            below = [s for s in c.spaces(n) if s[0] <= floor + CLIMB and s[1] >= floor + 64]
            if below:
                f, _, wet = max(below)
                if (n, f) not in seen:
                    deep = wet - f if wet else 0.0
                    seen[n, f] = deep, any(holds(v, n[0] * CELL + 16, n[1] * CELL + 16, f, f + 60) for v in ends)
                    todo.append((n, f, deep))
    return seen


def report(game, number):
    name = "d2_coast_" + number
    c = waters.Columns.__new__(waters.Columns)
    c.half = 40
    c.__init__(game, name)
    for e in c.entities:
        if e.kind == "func_vehicleclip" and not e.name:
            for b in c.scene.brushes_of(int(e.keys["model"][1:])):
                c.brush(b, "solid")
    saves = {e.name for e in c.entities if e.kind == "player_loadsaved"}
    ends = volumes(c, lambda e: e.keys.get("model", "").startswith("*") and e.keys.get("filtername", "").lower() in ("jeep_filter", "filter_class_vehicle") and any(o[1].lower() in saves for o in e.out))
    start, goal = WAYS[number]
    near = lambda seen: any(math.dist((x * CELL + 16, y * CELL + 16, f), goal) < 150 for (x, y), f in seen)
    dry = drive(c, ends, start, 1)
    print("%s: %d places reached without water, the end of the way among them: %s" % (name, len(dry), near(dry)))
    seen = drive(c, ends, start, ENGINE)
    wet = {k: v for k, v in seen.items() if v[0]}
    print("  through water not deeper than %d: %d places, the end among them: %s; wet %d" % (ENGINE, len(seen), near(seen), len(wet)))
    for title, chosen in ("the game goes on", [k for k, v in wet.items() if not v[1]]), ("the game ends", [k for k, v in wet.items() if v[1]]):
        depths = collections.Counter(min(200, int(wet[k][0] // 10 * 10)) for k in chosen)
        print("  %s: by depth, tens rounded down %s" % (title, dict(sorted(depths.items()))))
        groups = collections.defaultdict(list)
        for (x, y), f in chosen:
            groups[x // 32, y // 32].append((round(wet[(x, y), f][0]), x * CELL + 16, y * CELL + 16, round(f)))
        for g in sorted(groups.values(), key=len, reverse=True)[:12]:
            print("    %d places near (%d, %d, %d): depth %d to %d; not deeper than the engine %d" % (len(g), *g[len(g) // 2][1:], min(g)[0], max(g)[0], sum(p[0] <= ENGINE for p in g)))
    if any(v[0] > ENGINE and not v[1] for v in wet.values()):
        strip(drive(c, ends, start, math.inf))


def strip(seen):
    """the water in which the engine drowns and the game goes on: how wide, how deep"""
    line = [k[0] for k, v in seen.items() if ENGINE - 4 < v[0] <= ENGINE and not v[1]]
    end = {k[0] for k, v in seen.items() if v[1]}
    deep = [(k[0], v[0]) for k, v in seen.items() if v[0] > ENGINE and not v[1]]
    far = lambda cell, places: min((CELL * math.dist(cell, p) for p in places), default=math.inf)
    wide = sorted(far(p, end) for p in line[::20])
    back = [(far(p, line), d) for p, d in deep[::20]]
    print("  engine under water and the game goes on: %d places, up to %d deep" % (len(deep), max(d for _, d in deep)))
    print("    from depth %d to where the game ends: least %d, a tenth nearer than %d, middle %d" % (ENGINE, wide[0], wide[len(wide) // 10], wide[len(wide) // 2]))
    print("    depth by the way from there: %s" % {"%d to %d" % (a, a + 100): round(statistics.median(d for f, d in back if a <= f < a + 100)) for a in range(0, 600, 100) if any(a <= f < a + 100 for f, _ in back)})
    print("    back to depth %d: middle %d, nine of ten nearer than %d" % (ENGINE, statistics.median(f for f, _ in back), sorted(back)[len(back) * 9 // 10][0]))


def roll(game):
    """the speed that the gas of 15.5 holds in water, how far the buggy rolls when its engine has drowned, and how far a push of 100 takes it"""
    boxes = [from_triangles(p) for p in read_phy(game.read("models/buggy.phy"))["pieces"]]
    sizes = [math.prod(b.high[k] - b.low[k] for k in range(3)) for b in boxes]
    slows = lambda depth: math.log(2) / 0.5 * sum(s * min(1, max(0, (depth - b.low[2]) / (b.high[2] - b.low[2]))) for s, b in zip(sizes, boxes)) / sum(sizes)
    gas = [(0, 435), (0.27, 435), (0.5, 326), (0.75, 204), (0.95, 136), (1, 114)]

    def holds_speed(depth):
        for v in range(616):
            push = next(x + (y - x) * (v / 616 - a) / (b - a) for (a, x), (b, y) in zip(gas, gas[1:]) if v / 616 <= b)
            if push < slows(depth) * v:
                return v
        return 616

    def rolls(v, slope, depth=ENGINE):
        way, up = 0.0, slope < 0
        while v > 1:
            v -= (60 + slows(depth + way * slope) * v + (700 * -slope if up else 0)) * 0.002
            way += max(0, v) * 0.002
        return round(way)

    print("the gas holds, by depth:", {d: holds_speed(d) for d in (10, 15, 20, 25, 30, ENGINE)})
    print("rolls on after the engine has drowned, by speed and slope of the ground:", {v: {s: rolls(v, s) for s in (0.1, 0.2, 0.33)} for v in (246, 616, 880)})
    print("a push of 100 up the slope, from depth 60:", {s: rolls(100, -s, 60) for s in (0.1, 0.2, 0.33)})


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    assert holds([(0, 0, 1, 10), (0, 0, -1, 0), (1, 0, 0, 5)], 0, 0, 5, 20) and not holds([(0, 0, 1, 10), (1, 0, 0, 5)], 6, 0, 5, 20)
    for number in sys.argv[2:]:
        roll(Game(sys.argv[1])) if number == "roll" else report(Game(sys.argv[1]), number)
