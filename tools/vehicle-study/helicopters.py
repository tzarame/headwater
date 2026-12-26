"""Helicopters, APCs, dropships, mounted guns and scanners of the canals: paths, orders, numbers. See docs/behaviour/helicopter.md. Holds no game data.

python3 -P tools/vehicle-study/helicopters.py "<folder that holds hl2>" [paths] [orders] [apcs] [others] [data] [turns] [pace] [beams] [rockets]      40 seconds, almost all of it for paths
"""
import collections
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("combat-study", "sound-study", "model-study", "map-study")]
import check_sounds  # noqa: E402
import moves  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from model import read_phy  # noqa: E402
from reasons import on_player  # noqa: E402
from waters import Columns  # noqa: E402
from ways import CELL, ITEMS, Floors, read  # noqa: E402

Counter = collections.Counter
MAPS = ["d1_canals_" + n for n in "01 01a 02 03 05 06 07 08 09 10 11 12 13".split()]
BEAMS = [(3224, 3400, 1494), (3416, 2824, 1726), (3288, 2520, 1778), (3464, 1704, 1689), (3576, 1240, 1824), (3352, 1048, 1480),
         (3112, 552, 1498), (3224, 40, 1718), (3224, -264, 1778), (3176, -1224, 1792), (3128, -1864, 1536)]
FLIGHT = "settrack", "flytospecifictrackviapath"


def orders_to(entities, e):
    """(sender, connection) of everything that names e, also with a star"""
    for x in entities:
        for o in x.out:
            to = o[1].lower()
            if e.name and (to == e.name or to.endswith("*") and e.name.startswith(to[:-1])):
                yield x, o


def follow(tracks, name):
    """(tracks from this one on, is it a ring)"""
    way = []
    while name in tracks and name not in way:
        way.append(name)
        name = tracks[name].keys.get("target", "").lower()
    return way, name in way


def lead(tracks, name):
    """The same for the tracks that lead to this one: the order names the end of the flight"""
    way = []
    while name in tracks and name not in way:
        way.insert(0, name)
        name = next((n for n, t in tracks.items() if t.keys.get("target", "").lower() == way[0]), "")
    return way, name in way


def paths(game, maps):
    for name in MAPS:
        entities = maps[name][1]
        flyers = [e for e in entities if e.kind in ("npc_helicopter", "npc_combinedropship")]
        if not flyers:
            continue
        ground = Columns(game, name)
        tracks = {e.name: e for e in entities if e.kind in ("path_track", "path_corner")}
        print(name)
        for e in flyers:
            told = [(o[2].lower(), o[3].lower()) for _, o in orders_to(entities, e) if o[2].lower() in FLIGHT] + [("target", e.keys.get("target", "").lower())]
            shown = set()
            for order, start in dict.fromkeys(told):
                way, ring = lead(tracks, start) if order == FLIGHT[1] else follow(tracks, start)
                if not way or set(way) <= shown:
                    continue
                shown |= set(way)
                points = [tracks[w].point() for w in way]
                steps = [math.dist(a, b) for a, b in zip(points, points[1:] + points[:1] * ring)]
                heights = []
                for x, y, z in points:
                    below = [max(floor, water or floor) for floor, _, water in ground.spaces((int(x // 16), int(y // 16))) if floor < z]
                    heights += [z - below[-1]] if below else []
                print("  %s %s %s: %d tracks%s, %d long, radius of a track %s, above the ground or water %s" % (
                    e.name or e.kind, {FLIGHT[0]: "from", FLIGHT[1]: "up to"}.get(order, "starts with"), start, len(way), ", a ring" if ring else "", sum(steps), sorted({float(tracks[w].keys.get("radius") or 0) for w in way}),
                    "%d to %d" % (min(heights), max(heights)) if heights else "no floor below"))


def orders(game, maps):
    total = Counter()
    for name in MAPS:
        for i, e in enumerate(maps[name][1]):
            if e.kind == "npc_helicopter":
                got = Counter(o[2] for _, o in orders_to(maps[name][1], e))
                total.update(got)
                print("  %s #%d %s bits %d, grace %s: %s; says %s" % (name, i, e.name, e.flags, e.keys.get("graceperiod"), dict(got), ["%s -> %s %s" % o[:3] for o in e.out]))
    print("all orders on the way:", dict(total.most_common()))
    print("objects that keep it away:", dict(Counter((n, e.kind) for n in MAPS for e in maps[n][1] if e.kind.startswith("npc_heli_"))))
    keys = Counter()
    for name in MAPS:
        for e in maps[name][1]:
            for o in e.out:
                if e.kind == "npc_helicopter" and o[0].lower() in ("ondeath", "onshotdown"):
                    keys[name, o[1], o[2]] += 1
    print("what waits for its death:", dict(keys))


def apcs(game, maps):
    for name in MAPS:
        entities = maps[name][1]
        for i, e in enumerate(entities):
            if e.kind == "prop_vehicle_apc":
                driver = next(((k, d) for k, d in enumerate(entities) if d.keys.get("vehicle", "").lower() == e.name and e.name), None)
                print("  %s #%d %s at %s: %s; says %s; told %s" % (name, i, e.name, e.keys["origin"], "%s #%d bits %d" % (driver[1].kind, driver[0], driver[1].flags) if driver else "nobody drives",
                                                                 ["%s -> %s %s" % o[:3] for o in e.out], sorted({o[2] for _, o in orders_to(entities, e)})))
                if driver:
                    print("      driver told", ["%s from %s %s" % (o[2], x.kind, o[0]) for x, o in orders_to(entities, driver[1])], "says", ["%s -> %s" % o[:2] for o in driver[1].out])


def others(game, maps):
    guns = "firerate bullet_damage bullet_damage_vs_player maxrange yawrange pitchrange firespread persistence playerlocktimebeforefire".split()
    for name in MAPS:
        entities = maps[name][1]
        for i, e in enumerate(entities):
            if e.kind.startswith("func_tank"):
                print("  %s #%d %s %s bits %d: %s" % (name, i, e.kind, e.name, e.flags, {k: e.keys[k] for k in guns if k in e.keys}))
            if e.kind == "npc_combinedropship":
                print("  %s #%d dropship %s crate %s, told %s, says %s" % (name, i, e.name, e.keys.get("cratetype"), sorted({o[2] for _, o in orders_to(entities, e)}), ["%s -> %s %s" % o[:3] for o in e.out]))
            if e.kind == "npc_cscanner" and e.out:
                print("  %s #%d scanner %s says %s" % (name, i, e.name, ["%s -> %s %s" % o[:3] for o in e.out]))


def data(game, maps):
    for line in game.read("cfg/skill.cfg").decode("latin1").splitlines():
        if re.match(r"\s*sk_\w*(helicopter|apc|dropship|airboat|scanner|rpg)", line):
            print("  ", " ".join(line.split()))
    for path in ("combine_helicopter", "combine_helicopter/helicopter_bomb01", "combine_apc", "combine_dropship_container"):
        words = read_phy(game.read("models/%s.phy" % path))["text"]
        print("   %s: mass %s, movements %s" % (path, re.findall(r'"mass" "([\d.]+)"', words)[:1], ["%s %.2f" % (q["name"], moves.seconds(moves.middle(s, q))) for s, q in moves.everything(game, "models/%s.mdl" % path) if moves.middle(s, q)][:9]))
    sounds = check_sounds.Sounds(game)
    for name, entry in sorted(sounds.entries.items()):
        if name.startswith(("npc_attackhelicopter", "propapc", "missile.", "npc_combinedropship")):
            print("  ", name, entry.get("soundlevel"), ["%s%s" % (check_sounds.path(w)[6:], "" if sounds.files(w) else " MISSING") for w in entry["wave list"]])


def turns(game, maps):
    """legs between the tracks of all flyers of the game, and circles through three tracks in a row"""
    pick = lambda values: ["%.0f" % sorted(values)[int(s * (len(values) - 1))] for s in (0, 0.1, 0.25, 0.5)]
    for kind, speed in ("npc_helicopter", 900), ("npc_combinegunship", 650), ("npc_combinedropship", 0):
        legs, circles, none, count = [], [], 0, 0
        for name, (_, entities) in maps.items():
            tracks = {e.name: e for e in entities if e.kind == "path_track"}
            flyers = [e for e in entities if e.kind == kind] if not name.startswith("back") else []
            starts = [e.keys.get("target", "").lower() for e in flyers] + [o[3].lower() for e in flyers for _, o in orders_to(entities, e) if o[2].lower() in FLIGHT]
            for a in {w for s in starts for w in follow(tracks, s)[0]}:
                count += 1
                none += not float(tracks[a].keys.get("radius") or 0)
                b = tracks[a].keys.get("target", "").lower()
                c = tracks[b].keys.get("target", "").lower() if b in tracks and b != a else ""
                if b in tracks and b != a:
                    x, y = tracks[a].point(), tracks[b].point()
                    legs.append(math.dist(x, y))
                    if c in tracks and c != a:
                        z = tracks[c].point()
                        u, v, w = legs[-1], math.dist(y, z), math.dist(x, z)
                        s = (u + v + w) / 2
                        area = math.sqrt(max(0, s * (s - u) * (s - v) * (s - w)))
                        circles += [u * v * w / 4 / area] if area > 1 else []
        print("  %s: %d tracks, %d without a radius; legs, least, 1 of 10, quarter, middle: %s; radius of a turn: %s%s" % (
            kind, count, none, pick(legs), pick(circles), ", 9 of 10 at %d a second need %.0f" % (speed, speed**2 / float(pick(circles)[1])) if speed else ""))


def flown(points, near, speed, pull):
    """(length, seconds) of a flight from track to track by helicopter.md, 2.3: it aims at the next one, and changes its speed by `pull` in a second"""
    at, v, t, length = list(points[0]), [0.0, 0.0, 0.0], 0.0, 0.0
    for goal, close, leg in zip(points[1:], near[1:], map(math.dist, points, points[1:])):
        length, last = length + leg, math.inf
        while t < 600:
            far = math.dist(at, goal)
            if far < close or last < far < leg / 2:      # there, or already past it
                break
            last = far
            want = [speed * (g - a) / far - u for g, a, u in zip(goal, at, v)]
            size = math.hypot(*want)
            v = [u + w * min(1, pull * 0.02 / size) if size else u for u, w in zip(v, want)]
            at, t = [a + u * 0.02 for a, u in zip(at, v)], t + 0.02
    return length, t


def pace(game, maps):
    """how fast the helicopter gets along the whole way of a map, turns included, against a boat at 598"""
    for name in "d1_canals_09", "d1_canals_10":
        entities = maps[name][1]
        tracks = {e.name: e for e in entities if e.kind == "path_track"}
        starts = {o[3].lower() for e in entities if e.kind == "npc_helicopter" for _, o in orders_to(entities, e) if o[2].lower() in FLIGHT} | {e.keys.get("target", "").lower() for e in entities if e.kind == "npc_helicopter"}
        way = max((follow(tracks, s)[0] for s in starts if s in tracks), key=len)
        points, near = [tracks[w].point() for w in way], [float(tracks[w].keys.get("radius") or 0) or 100 for w in way]
        for pull in (300, 450, 600, 900):
            got = {speed: flown(points, near, speed, pull) for speed in (600, 700, 800, 900, 1000, 1200)}
            print("  %s, %d tracks, %.0f long, pull %d: along the way" % (name, len(way), got[600][0], pull), {k: round(long / t) for k, (long, t) in got.items()})
            assert pull != 300 or got[900][0] / got[900][1] < 598
            assert pull != 450 or got[600][0] / got[600][1] < 1.05 * 598 and got[900][0] / got[900][1] > 1.2 * 598


def in_sight(floors, a, b):
    """Is the way between two points free of everything solid that stands still"""
    d, steps = [q - p for p, q in zip(a, b)], int(math.dist(a, b) // 32) + 1
    near = {s for k in range(steps + 1) for s in floors.under.get(tuple(int((a[i] + d[i] * k / steps) // ITEMS) for i in (0, 1)), ())}
    for planes in (floors.shapes[s][0] for s in near if not floors.shapes[s][1]):
        low, high = 0.0, 1.0
        for *n, far in planes:
            here, turn = sum(u * v for u, v in zip(n, a)) - far, sum(u * v for u, v in zip(n, d))
            if turn < -1e-9:
                low = max(low, -here / turn)
            elif turn > 1e-9:
                high = min(high, -here / turn)
            elif here > 0:
                high = -1
        if low < high:
            return False
    return True


def beams(game, maps):
    """How much of the way under the bridge of d2_coast_08 the gunship sees, and how many of the ten bullets of a burst that are on the target hit: helicopter.md, 12.3"""
    floors = Floors(game, "d2_coast_08")
    tracks = [e.point() for e in maps["d2_coast_08"][1] if e.kind == "path_track" and re.match("path_(a|b|connector)", e.name.lower())]
    free = count = 0
    for a, b in zip(BEAMS, BEAMS[1:]):      # way-coast.md, 3.6
        n = max(1, int(math.dist(a, b) // 120))
        for x, y, z in ([u + (v - u) * k / n for u, v in zip(a, b)] for k in range(n)):
            under = [f for f, _ in floors.spaces((int(x // CELL), int(y // CELL))) if abs(f - z) < 200]
            if under:
                chest = x, y, min(under, key=lambda f: abs(f - z)) + 47
                near = [t for t in tracks if 900 < math.dist(t, chest) < 2500]
                free, count = free + sum(in_sight(floors, t, chest) for t in near), count + len(near)
    print("  %.0f%% of the straight ways from its path to the chest of the player are free" % (100 * free / count))
    for cone in (2.5, 2, 1.5, 1.25, 1):
        print("  cone %.2f: hits of 10" % cone, {way: "%.1f, 100 health in %.0f s" % (10 * on_player(way, cone), 100 / 3 / on_player(way, cone) / 10 * 3.7) for way in (900, 1300, 1700, 2100, 2500)})
    assert 0.2 < free / count < 0.4 and 28 < 100 / 3 / on_player(1700, 1.25) / 10 * 3.7 < 32


class Open(Floors):
    """Without the brushes that stop nothing but vehicles"""

    def __init__(self, game, name):
        self.clips = [int(e.keys["model"][1:]) for e in read(game, name)[1] if e.kind == "func_vehicleclip"]
        super().__init__(game, name)

    def brush(self, number, water=False):
        super().brush(number, water or any(number in self.scene.brushes_of(k) for k in self.clips))


def flight(car, nose, goal, rate, floors=None, course=(0, 0, 0)):
    """The rocket of an APC by helicopter.md, 6.3: (what happens, after how many seconds, how far from the goal then)"""
    p, d, t = [car[0] + 52 * nose[0], car[1] + 52 * nose[1], car[2] + 76], [nose[0] / 2**0.5, nose[1] / 2**0.5, 0.5**0.5], 0.0
    speed, most, last = 300 * 2**0.5, math.radians(rate) / 100, p
    for n in range(1, 801):
        g = [a + b * t for a, b in zip(goal, course)]
        way, far = [a - b for a, b in zip(g, p)], math.dist(g, p)
        ahead = sum(a * b for a, b in zip(d, way)) / far
        if t >= 1:
            speed, angle = 700, math.acos(max(-1, min(1, ahead)))
            aside = [w / far - ahead * a for w, a in zip(way, d)]
            size = math.hypot(*aside)
            if angle <= most or size < 1e-9:
                d = [w / far for w in way]
            elif far >= 200 or ahead > 0:
                d = [math.cos(most) * a + math.sin(most) * b / size for a, b in zip(d, aside)]
        p, t = [a + b * speed / 100 for a, b in zip(p, d)], n / 100
        if math.dist(p, g) < 24:
            return "hit", t, 0
        if floors and n % 5 == 0:
            if not in_sight(floors, last, p):
                return "wall", t, math.dist(p, g)
            last = p
        if not floors and p[2] < 0:
            return "ground", t, math.dist(p, g)
    return "end", t, math.dist(p, g)


def rockets(game, maps):
    """How fast the rocket of an APC has to turn: helicopter.md, 6.5"""
    west, turret, car = (-1, 0), (2116, 6208, 66), (-10516, -6944, -576)
    floors = {name: Open(game, name) for name in ("d1_canals_01a", "d1_canals_07")}
    seen = [x for x in range(3136, 900, -50) if in_sight(floors["d1_canals_01a"], (x, 6640 if x > 2000 else 6570, 400), turret)]
    print("  d1_canals_01a: its driver sees the point at the turret from x", seen)
    cases = [("d1_canals_01a", "from x %d" % x, (x, y, z), turret) for x, y, z in ((2379, 6652, 256), (2235, 6637, 256), (2082, 6623, 256), (901, 6559, 264))]
    cases += [("d1_canals_07", "hint 1", car, (-10760, -9040, -967)), ("d1_canals_07", "hint 2", car, (-10554, -8027, -881))]
    for name, what, place, goal in cases:
        print("  %s %s:" % (name, what), {rate: "%s %.1f s, %.0f away" % flight(place, west, goal, rate, floors[name]) for rate in (45, 60, 90, 120, 150)})
    assert flight(cases[1][2], west, turret, 90, floors["d1_canals_01a"])[0] == "wall" and flight(cases[1][2], west, turret, 120, floors["d1_canals_01a"])[0] == "hit"
    ways = 300, 600, 800, 1000, 1300, 1700, 3000
    harm = lambda rate, way, side, course=(0, 0, 0): max(0, 50 * (1 - flight((0, 0, 0), (0, 1), (way * math.sin(side), way * math.cos(side), 36), rate, None, course)[2] / 200))
    for rate in (60, 90, 120, 150):
        sides = [math.radians(a) for a in (0, 45, 90, 135, 180)]
        stands = [harm(rate, way, 0) for way in ways]
        boat = [sum(harm(rate, way, a, (616 * s * math.cos(a), -616 * s * math.sin(a), 0)) for a in sides for s in (1, -1)) / 10 for way in ways]
        print("  %d a second, harm at %s: stands before its nose %s; boat at 616 across %s" % (rate, ways, ["%.0f" % h for h in stands], ["%.0f" % h for h in boat]))


if __name__ == "__main__":
    ring = {"a": "b", "b": "c", "c": "b"}
    fake = {k: collections.namedtuple("Track", "keys")({"target": v}) for k, v in ring.items()}
    assert follow(fake, "a") == (["a", "b", "c"], True) and follow({"a": fake["a"]}, "a") == (["a"], False)
    g = Game(sys.argv[1])
    all_maps, sections = load(g), dict(paths=paths, orders=orders, apcs=apcs, others=others, data=data, turns=turns, pace=pace, beams=beams, rockets=rockets)
    for section in sys.argv[2:] or sections:
        print("==", section)
        sections[section](g, all_maps)
