"""The ways of the documents walked again by a square body among the loose things of a map: prop_physics, prop_dynamic, prop_static, func_physbox and
func_breakable. Tells every place where a thing leaves less room than the body needs, how much is left, and what the thing is. Results: section
"Вещи на дороге" of docs/behaviour/way-eli-town.md, way-ravenholm.md and way-coast.md. Holds no game data.

python3 -P tools/map-study/narrow.py "<folder that holds hl2>" d1_town_01 [wide=30]             all ways of the map from WAYS, 10 to 90 seconds
python3 -P tools/map-study/narrow.py "<folder that holds hl2>" d2_coast_03 2                     one of them, counted from 0
python3 -P tools/map-study/narrow.py "<folder that holds hl2>" d1_eli_02 x,y,z x,y,z [more]     another way
python3 -P tools/map-study/narrow.py "<folder that holds hl2>" d1_town_01 leap                   straight jumps over the gap in the hanging bridge

A body may go through a loose thing at a high price, so it does that only where the way round is long. There the room is measured again on a grid of 4 units
with everything in place, so the room told may be up to 4 too small, never too large. Doors, lifts and people are not there; what stands on a door or a train
moves with it and is left out too.
"""
import collections
import copy
import math
import os
import re
import sys

sys.path[:0] = [os.path.dirname(os.path.abspath(__file__))]
import onfoot  # noqa: E402
import waters  # noqa: E402
from bodies import Thing, clean, read_phy, solids, turn  # noqa: E402
from waters import ROOM, Columns, Game  # noqa: E402

LOOSE = ("prop_physics", "prop_dynamic", "func_physbox", "func_breakable")
WIDE, TALL, FINE = 32, 72, 4
THROUGH, WALL, ON, UNDER = 6, 1000, 3, 3  # price of a unit of way through a loose thing, through a static one, on top of one, ducked under one
WIDTHS = (32, 30, 28, 26, 24, 20, 16, 12, 8)
CAVES = ("d1_town_04",)  # here a roof of ground closes the space above a brush or a model; elsewhere that would be the void under a hill
LEAPS = {"d1_town_01": ((760, 870, 100, 200), (690, 790, 264, 330), -3392)}  # two parts of a floor (x, x, y, y) and its height
WAYS = {  # places of the way documents; a new line where a lift, a ladder, a leap from a height or a ride is between them
    "d1_eli_02": ["-3096,3200,-2920 -3400,3608,-2992"],
    "d1_town_01": ["4280,-2856,-3768 3992,-1432,-3840 3240,-1448,-3784 2616,-1096,-3840 2200,-1500,-3776 1800,-1752,-3776",
                   "1800,-1752,-3776 1896,-1496,-3800 2008,-1368,-3840 1368,-984,-3776 968,-952,-3712 840,-456,-3694 424,-328,-3672",
                   "840,-1224,-3776 344,-600,-3488 337,-240,-3650",
                   "316,-60,-3324 548,-170,-3392 568,-430,-3392 744,-544,-3520 1040,-449,-3480 1224,-392,-3518 1320,-296,-3648 1430,-20,-3648",
                   "990,-10,-3388 800,160,-3392", "720,304,-3400 576,448,-3380 350,544,-3348 219,560,-3330 190,360,-3330"],
    "d1_town_01a": ["200,360,-3328 152,-104,-3260 60,-269,-3260 -24,-300,-3262 -24,392,-3328 -24,600,-3328 -120,728,-3278 -840,760,-3280 -840,936,-3440 -616,712,-3440"],
    "d1_town_02": ["-760,808,-3440 -1672,664,-3440 -1800,600,-3072 -2168,744,-3072 -2504,760,-3250 -2700,700,-3136 -2850,850,-3140", "-2944,896,-3560 -3648,-400,-3584",
                   "-3752,-24,-3456 -3678,299,-3300 -3448,664,-3326 -3464,904,-3326 -3448,1144,-3443 -3560,1608,-3280 -4100,1459,-3270",
                   "-4352,1495,-3140 -4317,1230,-3040 -4872,600,-3264 -5184,2176,-3230"],
    "d1_town_02a": ["-5258,1800,-3228 -6504,2104,-3390 -7216,1680,-3390 -7336,816,-3390 -7584,416,-3390 -8168,880,-3390 -8168,160,-3390 -7672,-376,-3390",
                    "-7672,-376,-3390 -7564,-218,-3390 -6716,-471,-3264 -6584,-664,-3264"],
    "d1_town_03": ["-3640,-456,-3584 -2616,-968,-3600 -2136,-1368,-3672 -1944,-1944,-3664 -2056,-1576,-3504 -1464,-1704,-3660 -1052,-1432,-3520 -1432,-1256,-3456 -2208,-1224,-3392",
                   "-2488,-1416,-3419 -2888,-1384,-3480 -2984,-1354,-3352 -3304,-1320,-3352 -3606,-1176,-3296 -3660,-900,-3360", "-3896,-760,-3360 -3896,-504,-3400 -3752,-136,-3408 -3752,8,-3456"],
    "d1_town_04": ["892,-1300,-3640 744,-1384,-3656 536,-1336,-4288 444,-1650,-4795", "1160,-968,-5086 1016,-840,-4996 1192,-632,-4928 1300,-616,-4912 1420,-620,-5100", "1420,-620,-5100 1896,-280,-5110 1920,100,-5100",
                   "2280,1150,-5870 1180,1150,-5870", "-2064,1150,-4856 -2800,1150,-4856"],
    "d1_town_05": ["-10809,4248,896 -11976,4616,900 -11336,6536,900 -8200,7112,928", "-8200,7112,928 -4872,7960,896 -3960,7668,1036 -2072,7480,900 -2024,8776,900 -1400,9900,896"],
    "d2_coast_01": ["-7600,-10500,896 -7872,-8626,896", "-9400,-8000,300 -7000,-5000,300 -5048,-2568,540 -5000,-1064,860 -5578,41,1000 -7800,500,1060",
                    "-8650,500,1024 -9400,500,1024 -12344,660,1500 -12840,660,1534"],
    "d2_coast_03": ["-6912,-13700,1032 -6376,-10536,334 -5192,-5992,494", "-5192,-5992,494 -4400,-3000,73 -3288,3400,58", "-3288,3400,58 -250,9000,260", "-250,9000,260 7000,4600,400",
                    "7000,4600,400 8700,4400,256 8870,4040,256 8518,4270,256 8240,4800,400 7938,5250,400 7480,6140,500 5432,6936,603", "5432,6936,603 5032,8280,624 5016,9544,707 6656,13320,13"],
    "d2_coast_04": ["-9600,-432,112 3205,-1430,18", "2472,-2104,244 2213,-2792,414 4104,-2648,384 4504,-1688,256", "5600,-3300,384 5807,-4400,430", "5600,-3300,384 6050,-3700,384 6050,-4544,384 4300,-5650,640",
                    "-1826,1300,1000 2450,3700,1040 2370,5440,1100 1090,10500,1500", "1090,10500,1500 -3072,10496,1800"],
    "d2_coast_05": ["9728,-12032,1800 1500,-9200,1270", "1500,-9200,1270 -1000,-11300,890 -3300,-12600,754", "-3300,-12600,754 -5700,-11400,730 -5700,-11260,851", "-6000,-9800,850 -3800,-7600,1190",
                    "-3800,-7600,1190 -3833,-4136,1336", "-4530,-1500,1100 -4530,-900,1100 -3600,0,1088 -2966,288,1088 -1464,1016,1254 1576,2008,1344", "1576,2008,1344 2100,5600,1350"],
}


def grid(size):
    waters.CELL = onfoot.CELL = size


class Body(Columns):
    """left: things that are out of the way; gone: leaves of doors; window: (x, y, x, y), nothing is outside of it"""

    left, gone, window = frozenset(), frozenset(), None

    def add(self, low, high, planes, kind, thing=None):
        sides = [(1, 0, 0, high[0]), (-1, 0, 0, -low[0]), (0, 1, 0, high[1]), (0, -1, 0, -low[1])]
        room = 0 if kind == "water" else WIDE / 2
        super().add([v - room for v in low], [v + room for v in high], list(planes) + sides, kind, thing)

    def cuts(self, cell):
        if cell not in self.cache:
            self.cache[cell] = list(super().cuts(cell))
        return [c for c in self.cache[cell] if c[4] not in self.left and c[4] not in self.gone]

    def spaces(self, cell):
        w = self.window
        if w and not (w[0] <= cell[0] * waters.CELL <= w[2] and w[1] <= cell[1] * waters.CELL <= w[3]):
            return []
        return super().spaces(cell)

    def but(self, left, **changed):
        """the same map without these things; another width or window needs a fresh cache"""
        c = copy.copy(self)
        c.left, c.known, c.tilts = frozenset(left), {}, {}
        if changed:
            c.cache = {}
            vars(c).update(changed)
        return c


class Through:
    """spaces of the full map, then those that only a thing closes"""

    def __init__(self, full, loose):
        self.full, self.bare, self.loose, self.known = full, full.but(loose), loose, {}
        self.harm, self.ladders = full.harm, full.ladders
        self.tilts = collections.ChainMap(full.tilts, self.bare.tilts)

    def spaces(self, cell):
        if cell not in self.known:
            free = self.full.spaces(cell)
            floors = {s[0] for s in free}
            self.known[cell] = free + [s for s in self.bare.spaces(cell) if s[0] not in floors]
        return self.known[cell]

    def closed(self, cell, number):
        """the things in this space"""
        floor, ceiling, _ = self.spaces(cell)[number]
        if number < len(self.full.spaces(cell)):
            return set()
        return {c[4] for c in self.full.cuts(cell) if c[4] in self.loose and c[0] < min(ceiling, floor + ROOM) and c[1] > floor + 0.01}

    def touched(self, cell, number):
        """("on" or "under", things) if a loose thing carries the body here or makes it duck"""
        floor, ceiling, _ = self.spaces(cell)[number]
        plain = {s[0]: s for s in self.bare.spaces(cell)}
        if floor not in plain:
            return "on", {c[4] for c in self.full.cuts(cell) if c[4] in self.loose and abs(c[1] - floor) < 0.01}
        if ceiling - floor < TALL <= plain[floor][1] - floor:
            return "under", {c[4] for c in self.full.cuts(cell) if c[4] in self.loose and abs(c[0] - ceiling) < 0.01}

    def toll(self, cell, number):
        if number >= len(self.full.spaces(cell)):
            return WALL if any(t.kind == "prop_static" for t in self.closed(cell, number)) else THROUGH
        touched = self.touched(cell, number)
        return 0 if not touched else ON if touched[0] == "on" else UNDER


def load(game, name, wide):
    c = Body.__new__(Body)
    c.cache, c.half = {}, wide / 2
    c.__init__(game, name)
    onfoot.harms_and_ladders(c)
    made = {v.lower() for e in c.entities if e.kind == "point_template" and not e.flags & 1 for k, v in e.keys.items() if k.lower().startswith("template")}
    movers = {e.name for e in c.entities if e.kind.startswith(("func_door", "func_track", "func_train", "func_move", "func_rot", "momentary", "prop_door"))}
    parent = lambda e: e.keys.get("parentname", "").lower().split(",")[0]
    c.gone = frozenset(s[2] for s in c.shapes if s[2] and s[2].entity and parent(s[2].entity) in movers - {""})
    for i, e in enumerate(c.entities):
        debris = 4 if e.kind.startswith("prop_physics") else 16384 if e.kind == "func_physbox" else 0
        if not e.kind.startswith(LOOSE) or e.flags & debris or e.name and e.name in made or parent(e) in movers - {""}:
            continue
        shape = c.scene.shape(e)
        if shape:
            rows, place = turn(e.keys.get("angles", "0 0 0").split()), [float(v) for v in e.keys.get("origin", "0 0 0").split()]
            t = Thing(e.kind, i, [b.moved(rows, place) for b in shape], entity=e)
            for b in t.bodies:
                c.add(b.low, b.high, [(*n, max(sum(n[k] * p[k] for k in range(3)) for p in b.points)) for n in b.normals], "solid", t)
    return c


def mass(game, c, t):
    e = t.entity
    model, script = clean(e.keys["model"]), re.search(r"mass,\s*([\d.]+)", e.keys.get("overridescript", ""))
    if script:
        own = float(script[1])
    elif model[0] == "*":
        own = float(solids(c.scene.collision[int(model[1:])][1])[0].get("mass", 0))
    else:
        own = sum(float(k["mass"]) for k in solids(read_phy(game.read(model[:-4] + ".phy"))["text"]))
    return own * (float(e.keys.get("massscale") or 0) or 1)


def words(game, c, t):
    low, high = t.box()
    size = "%d x %d x %d" % tuple(b - a for a, b in zip(low, high))
    if t.kind == "prop_static":
        return "prop_static %d %s, %s" % (t.number, c.m.props[t.number]["model"].split("/")[-1], size)
    e = t.entity
    more = [k + " " + e.keys[k] for k in ("health", "parentname", "startdisabled", "damagetoenablemotion", "forcetoenablemotion") if e.keys.get(k, "0") not in ("0", "")]
    return "#%d %s %s %s, %s, %d kg, bits %d%s" % (t.number, t.kind, e.name, e.keys["model"].split("/")[-1], size, mass(game, c, t), e.flags, "".join(", " + m for m in more))


def widest(full, left, a, b, window, widths=WIDTHS):
    """the widest body of the list that gets from a to b inside of the window"""
    old = waters.CELL
    grid(FINE)
    try:
        for wide in widths:
            c = full.but(left, half=wide / 2, window=window)
            if all(c.spaces((int(p[0] // FINE), int(p[1] // FINE))) for p in (a, b)) and onfoot.walk(c, a, b):
                return wide
        return 0
    finally:
        grid(old)


def near(c, p):
    """the closest place where a body fits: a point of a document may be nearer to a wall than half a body"""
    size, best = waters.CELL, []
    for x in range(int((p[0] - 56) // size), int((p[0] + 56) // size) + 1):
        for y in range(int((p[1] - 56) // size), int((p[1] + 56) // size) + 1):
            for i, s in enumerate(c.spaces((x, y))):
                q = *onfoot.middle((x, y)), onfoot.stand(s)
                best.append((math.dist(p[:2], q[:2]) + 2 * abs(p[2] - q[2]) + 200 * bool(c.closed((x, y), i)), q))
    return min(best, default=(0, p))[1]


def study(full, loose, a, b):
    """[(what, place, room, things, those of them that have to go)], the way, and if something is closed the way that touches nothing; None if there is no way"""
    c = Through(full, loose)
    a, b = near(c, a), near(c, b)
    way = onfoot.walk(c, a, b)
    if not way:
        return None
    at = lambda k: (*onfoot.middle(way[k][0]), onfoot.stand(c.spaces(way[k][0])[way[k][1]]))
    shut, found, k = [c.closed(cell, i) for cell, i, _ in way], [], 0
    while k < len(way):
        if shut[k]:
            end = k
            while end + 1 < len(way) and (shut[end + 1] or end + 2 < len(way) and shut[end + 2]):
                end += 1
            before, after, things = at(max(0, k - 2)), at(min(len(way) - 1, end + 2)), set().union(*shut[k : end + 1])
            xs, ys = zip(*(at(q)[:2] for q in range(max(0, k - 2), min(len(way), end + 3))))
            window = min(xs) - 160, min(ys) - 160, max(xs) + 160, max(ys) + 160
            room = widest(full, (), before, after, window)
            if room < full.half * 2:
                need = {t for t in things if len(things) == 1 or widest(full, things - {t}, before, after, window, (full.half * 2,)) == 0}
                found.append(("closed", at(k), room, things, need))
            k = end
        else:
            touched = c.touched(*way[k][:2])
            rise = at(k)[2] - at(k - 1)[2] if k else 0
            if touched and (touched[0] == "under" or rise > 20) and not (found and found[-1][0] == touched[0] and found[-1][3] & touched[1]):
                found.append((touched[0], at(k), rise if touched[0] == "on" else c.spaces(way[k][0])[way[k][1]][1] - at(k)[2], touched[1], set()))
        k += 1
    around = any(f[0] == "closed" for f in found) and (onfoot.walk(full, a, b) or ())
    return found, way, around


def leaps(full, wide, tall, first, second, height):
    """[(length, from, to)] of the straight running jumps from one part of a floor to the other in which the body touches nothing"""
    grid(FINE)
    c, up, out = full.but((), half=wide / 2), math.sqrt(2 * onfoot.FALL * onfoot.JUMP), []
    cell = lambda x, y: (int(x // FINE), int(y // FINE))
    spots = [[(x, y) for x in range(p[0], p[1], 8) for y in range(p[2], p[3], 8) if any(abs(onfoot.stand(s) - height) < 14 for s in c.spaces(cell(x, y)))] for p in (first, second)]
    for a in spots[0]:
        for b in spots[1]:
            far = math.dist(a, b)
            for k in range(1, int(far / 4) + 1):
                part, t = 4 * k / far, 4 * k / onfoot.RUN
                z = up * t - onfoot.FALL * t * t / 2 + height
                if z < height - 14 or any(low < z + tall and high > z + 14 for low, high, kind, *_ in c.cuts(cell(a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part)) if kind != "water"):
                    break
            else:
                out.append((round(far), a, b))
    return sorted(out)


def main(root, name, *rest):
    wide = next((int(a[5:]) for a in rest if a.startswith("wide=")), WIDE)
    given = [a for a in rest if "," in a]
    ways = [given] if given else [w.split() for w in WAYS[name]]
    ways = [ways[int(a)] for a in rest if a.isdigit()] or ways
    ways = [[tuple(float(v) for v in a.split(",")) for a in w] for w in ways]
    game = Game(root)
    full = load(game, name, wide)
    if name in CAVES:
        full.shapes = [(planes, "solid" if kind == "shell" else kind, thing) for planes, kind, thing in full.shapes]
    if "leap" in rest:
        for tall in (TALL, ROOM):
            found = leaps(full, wide, tall, *LEAPS[name])
            print("%s, %d wide and %d high: %d jumps pass, the shortest %s" % (name, wide, tall, len(found), found[:1]))
        return
    things = {s[2] for s in full.shapes if s[2]}
    loose = {t for t in things if t.kind.startswith(LOOSE)}
    still = {t for t in things if t.kind == "prop_static"}
    for a, b in ((a, b) for w in ways for a, b in zip(w, w[1:])):
        print("%s: (%d, %d, %d) to (%d, %d, %d), %d wide" % (name, *a, *b, wide))
        for size, some, room in ((16, loose, 9000), (8, loose, 700), (8, loose | still, 700)):  # a door of 47 may fall between the columns of 16
            grid(size)
            window = min(a[0], b[0]) - room, min(a[1], b[1]) - room, max(a[0], b[0]) + room, max(a[1], b[1]) + room
            out = study(full.but((), half=wide / 2, window=window), some, a, b)
            if out:
                break
        if not out:
            print("    no way")
            continue
        found, way, around = out
        print("    %d units, columns of %d%s" % (len(way) * waters.CELL, waters.CELL, ", through static things" if len(some) > len(loose) else ""))
        if around is not False:
            print("    without touching anything: %s" % ("%d units" % (len(around) * waters.CELL) if around else "no way"))
        for what, p, room, some, need in found:
            print("    %s at (%d, %d, %d): %s" % (what, *p, {"closed": "%d wide is left", "on": "up %d", "under": "%d high is left"}[what] % room))
            for t in sorted(some, key=lambda t: (t not in need, t.number)):
                print("       %s %s" % ("*" if t in need else " ", words(game, full, t)))


def self_check():
    """a wall with an opening of 100 and a chest in it: past 40 the body goes, past 24 it does not, and 20 is found"""
    for gap, room in ((40, None), (24, 20)):
        c = Body.__new__(Body)
        c.cache, c.known, c.tilts, c.shapes, c.under, c.wet, c.harm, c.ladders, c.half = {}, {}, {}, [], collections.defaultdict(list), [], [], [], WIDE / 2
        chest = Thing("prop_physics", 1)
        for low, high, t in (((-200, -200, -8), (200, 200, 0), None), ((-200, -200, 200), (200, 200, 208), None), ((-8, 50, 0), (8, 216, 200), None), ((-8, -216, 0), (8, -50, 200), None), ((-20, gap - 50, 0), (20, 50, 87), chest)):
            c.add(low, high, [(0, 0, 1, high[2]), (0, 0, -1, -low[2])], "solid", t)
        found, way, around = study(c, {chest}, (-150, 0, 0), (150, 0, 0))
        assert [(f[0], f[2], f[4]) for f in found] == ([("closed", room, {chest})] if room else []) and around == (() if room else False), (gap, found, around)


if __name__ == "__main__":
    onfoot.self_check()
    self_check()
    main(*sys.argv[1:])
