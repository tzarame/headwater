"""How fast a boat has to be to get through the canals: a search over the still shape of a map. See docs/behaviour/vehicles.md, 6. Holds no game data.

python3 -P tools/vehicle-study/ways.py "<folder that holds hl2>" [05 06 ...]      a minute and a half for all maps, one core
python3 -P tools/vehicle-study/ways.py "<folder that holds hl2>" d2_coast_04 x,y,z x,y,z      the buggy between two places, 5 to 60 seconds; docs/behaviour/way-coast.md

The boat is a square of 96 units that follows the floor: it goes up slopes of at most 21 (then 37) degrees, falls from any height and flies from edges along a parabola.
Doors, props and clips for the player are not there. Not counted: turning, bouncing, the push of the water, speed lost on a slope.
"""
import collections
import math
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study", "physics-study")]
from bodies import Scene, turn  # noqa: E402
from check_maps import Entity  # noqa: E402
from gamefiles import Game, Map  # noqa: E402

CELL, ITEMS = 32, 128
SLOPES = (12, 24)  # steepest climb per cell: 21 degrees; then 37
HIGH = 56  # free height above the floor
GRAVITY = 600
SPEEDS = (300, 400, 500, 598)  # 598 is the top speed of the vehicle script
NUMBERS = "05 06 07 08 09 10 11 12 13".split()
REMOVED = ("clip_newmapspawnboatlaunch", "clip_2apc_exitblock", "clip_islandgatebypass_rightside")  # clips that signals take away before the boat has to pass
RAMPS = {"06": ("canals_physbox_teeterbridge01", None), "11": ("ramp", ((9016.5, 7925, -959), 33))}  # moved by the player: as drawn, or turned around the hinge


def speed_for(way, rise, angle, gravity=GRAVITY):
    """Speed with which a body that leaves an edge upwards at `angle` degrees passes `way` further and `rise` higher"""
    a = math.radians(angle)
    drop = way * math.tan(a) - rise
    return math.sqrt(gravity * way * way / (2 * math.cos(a) ** 2 * drop)) if drop > 0 else math.inf


def read(game, number):
    m = Map(game, "maps/%s.bsp" % (number if "_" in number else "d1_canals_" + number))
    text = m.data[m.lumps[0][0] : sum(m.lumps[0][:2])].decode("latin1")
    return m, [Entity(t) for t in re.findall(r"\{(.*?)\n\}", text, re.S)]


def box(m, e):
    """Corners of a brush entity in the world"""
    place = [float(v) for v in e.keys.get("origin", "0 0 0").split()] * 2
    return [a + b for a, b in zip(struct.unpack_from("<6f", m.data, m.lumps[14][0] + 48 * int(e.keys["model"][1:])), place)]


class Floors:
    """Free spaces of a column of the map: (floor or water, ceiling)"""

    def __init__(self, game, number):
        m, entities = read(game, number)
        self.scene = s = Scene(game, m, [e for e in entities if e.kind in ("func_wall", "func_brush", "func_physbox")], {})
        self.shapes, self.under, self.known = [], collections.defaultdict(list), {}
        for b in s.brushes_of(0):
            if s.brushes[b][2] & 0x30:
                self.brush(b, True)
        for e in entities:
            if e.kind == "func_vehicleclip" and e.name not in REMOVED:
                for b in s.brushes_of(int(e.keys["model"][1:])):
                    self.brush(b)
        for *_, t in s.still.all:
            if t.kind == "brush":
                self.brush(t.number)
            else:
                self.bodies(t.bodies, t.kind == "ground")
        name, moved = RAMPS.get(number, (None, None))
        for t in s.moving:
            if t.entity.name == name:
                bodies = t.bodies
                if moved:
                    (x, y, z), angle = moved
                    rows = turn((angle, 0, 0))
                    bodies = [b.moved(((1, 0, 0), (0, 1, 0), (0, 0, 1)), (-x, -y, -z)).moved(rows, (x, y, z)) for b in bodies]
                self.bodies(bodies)

    def brush(self, number, water=False):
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
        self.add(low, high, planes, water)

    def bodies(self, bodies, ground=False):
        for b in bodies:
            planes = [(*n, max(sum(n[i] * p[i] for i in range(3)) for p in b.points)) for n in b.normals]
            self.add(b.low, b.high, planes, shell=ground and b.top[2] > 0)

    def add(self, low, high, planes, water=False, shell=False):
        for x in range(int(low[0] // ITEMS), int(high[0] // ITEMS) + 1):
            for y in range(int(low[1] // ITEMS), int(high[1] // ITEMS) + 1):
                self.under[x, y].append(len(self.shapes))
        self.shapes.append((planes, water, shell))

    def spaces(self, cell):
        if cell in self.known:
            return self.known[cell]
        x, y, solid, water = cell[0] * CELL + CELL / 2 + 0.13, cell[1] * CELL + CELL / 2 + 0.17, [], []
        for k in self.under.get((int(x // ITEMS), int(y // ITEMS)), ()):
            planes, wet, shell = self.shapes[k]
            low, high = -1e9, 1e9
            for a, b, c, d in planes:
                rest = d - a * x - b * y
                if c > 1e-6:
                    high = min(high, rest / c)
                elif c < -1e-6:
                    low = max(low, rest / c)
                elif rest < 0:
                    high = -2e9
                    break
            if high - low > 0.01:
                (water if wet else solid).append((low, high, shell))
        out, top, ground = [], None, False
        for low, high, shell in sorted(solid):
            if top is not None and low - top >= HIGH and (ground or not shell):  # between a shell of ground and a brush below it is no room, only a gap
                floor = max([top] + [h for bottom, h, _ in water if bottom < low and top < h <= low + 1])
                if low - floor >= HIGH:
                    out.append((floor, low))
            if top is None or high > top:
                top, ground = high, shell
        self.known[cell] = out
        return out

    def roll(self, cell, z, climb):
        """The highest floor of a cell that a boat at height z can go on to"""
        return max((f for f, ceiling in self.spaces(cell) if f <= z + climb and ceiling >= max(z, f) + HIGH), default=None)


def cell_of(x, y):
    return int(x // CELL), int(y // CELL)


def middle(cell):
    return cell[0] * CELL + CELL / 2, cell[1] * CELL + CELL / 2


def around(cell, corners=False):
    x, y = cell
    yield from ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1))
    if corners:
        yield from ((x + 1, y + 1), (x + 1, y - 1), (x - 1, y + 1), (x - 1, y - 1))


def fly(floors, cell, z, direction, speed, climb):
    """(place, floor, way, angle) where a boat comes down that leaves a cell in a direction; None if there is no edge there"""
    (x, y), (dx, dy) = middle(cell), direction
    behind = floors.roll(cell_of(x - 2 * CELL * dx, y - 2 * CELL * dy), z, climb)
    if behind is None:
        return None
    slope = min(1, max(0, (z - behind) / (2 * CELL)))
    ahead = floors.roll(cell_of(x + CELL * dx, y + CELL * dy), z, climb)
    if ahead is not None and ahead >= z + slope * CELL - 8:
        return None
    for way in range(16, 4000, 16):
        height = z + slope * way - GRAVITY * way * way * (1 + slope * slope) / (2 * speed * speed)
        there = cell_of(x + way * dx, y + way * dy)
        floor = max((f for f, ceiling in floors.spaces(there) if f <= height + climb and ceiling >= max(height, f) + HIGH), default=None)
        if floor is None:
            return None
        if floor >= height - 1:
            level = [floors.roll(c, floor, 24) for c in around(there)]
            good = way >= 2 * CELL and None not in level and all(abs(f - floor) <= 20 for f in level)
            return (there, floor, way, math.degrees(math.atan(slope))) if good else None
    return None


def search(floors, start, goal, climb):
    """(speed that was enough or None, number of places, flights on the way found)"""
    key = lambda cell, z: (cell, round(z / 16))
    first = cell_of(*start[:2])
    z = floors.roll(first, start[2] + 16, climb)
    came, todo, edges, found = {key(first, z): None}, [(first, z)], {}, []
    directions = [(math.cos(k * math.pi / 16), math.sin(k * math.pi / 16)) for k in range(32)]

    def arrive(cell, z, before, flight=None):
        came[key(cell, z)] = before, flight
        todo.append((cell, z))
        if goal(*middle(cell), z):
            found.append(key(cell, z))

    for speed in (0,) + SPEEDS:
        waiting = list(edges.values()) if speed else []
        while (todo or waiting) and not found:
            while todo and not found:
                cell, z = todo.pop()
                for i, c in enumerate(around(cell, True)):
                    floor = floors.roll(c, z, climb * (1.4 if i > 3 else 1))
                    if floor is None:
                        continue
                    if floor < z - climb and key(cell, z) not in edges:
                        edges[key(cell, z)] = cell, z
                        waiting.append((cell, z))
                    if key(c, floor) not in came and all(floors.roll(n, floor, 48) is not None for n in around(c)):
                        arrive(c, floor, key(cell, z))
            if not speed:
                break
            cell, z = waiting.pop() if waiting else (None, None)
            for direction in directions if cell else ():
                flight = fly(floors, cell, z, direction, speed, climb)
                if flight and key(*flight[:2]) not in came:
                    arrive(*flight[:2], key(cell, z), (cell, z, *flight))
        if found:
            flights, reached = [], found[0]
            while came[reached]:
                reached, flight = came[reached]
                if flight:
                    flights.append(flight)
            return speed, len(came), flights[::-1]
    return None, len(came), []


def way(game, number):
    m, entities = read(game, number)
    start = next(e for e in entities if e.kind == "prop_vehicle_airboat").point()
    if number == "13":  # the last touch before the map changes by a signal
        e = next(e for e in entities if any(o[1].lower() == "canals_trigger_elitrans" for o in e.out))
    else:
        after = "d1_canals_" + NUMBERS[NUMBERS.index(number) + 1]
        e = next(e for e in entities if e.kind == "trigger_changelevel" and e.keys["map"].lower() == after and not e.flags & 2)
    low, high = box(m, e)[:3], box(m, e)[3:]
    goal = lambda x, y, z: all(a - 32 <= v <= b + 32 for a, v, b in zip(low, (x, y, z), high))
    floors = Floors(game, number)
    for climb in SLOPES:
        speed, places, flights = search(floors, start, goal, climb)
        print("d1_canals_%s: slopes up to %.0f degrees: %s, places %d" % (number, math.degrees(math.atan(climb / CELL)), "NOT REACHED" if speed is None else "%d units/s" % speed, places), flush=True)
        for cell, z, there, floor, length, angle in flights:
            print("    from (%d, %d, %d) up at %.0f degrees over %d units to (%d, %d, %d)" % (*middle(cell), z, angle, length, *middle(there), floor), flush=True)
        if speed == 0:
            break


def drive(game, name, start, there):
    """the same search between two places of any map"""
    floors, goal = Floors(game, name), lambda x, y, z: math.dist((x, y), there[:2]) < 100 and abs(z - there[2]) < 100
    for climb in SLOPES:
        speed, places, flights = search(floors, start, goal, climb)
        print("%s (%d, %d, %d) to (%d, %d, %d): slopes up to %.0f degrees: %s, places %d" % (name, *start, *there, math.degrees(math.atan(climb / CELL)), "NOT REACHED" if speed is None else "%d units/s" % speed, places), flush=True)
        for cell, z, to, floor, length, angle in flights:
            print("    from (%d, %d, %d) up at %.0f degrees over %d units to (%d, %d, %d)" % (*middle(cell), z, angle, length, *middle(to), floor), flush=True)
        if speed == 0:
            break


def self_check():
    for angle in (10, 22.4, 45):
        v = speed_for(300, 16, angle)
        a = math.radians(angle)
        t = 300 / (v * math.cos(a))
        assert abs(v * math.sin(a) * t - GRAVITY * t * t / 2 - 16) < 1e-6
    assert speed_for(100, 200, 45) == math.inf


if __name__ == "__main__":
    self_check()
    g = Game(sys.argv[1])
    if len(sys.argv) == 5 and "," in sys.argv[3]:
        drive(g, sys.argv[2], *([float(v) for v in a.split(",")] for a in sys.argv[3:]))
        sys.exit()
    for n in sys.argv[2:] or NUMBERS:
        way(g, n)
