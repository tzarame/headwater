"""Repeats the numbers of docs/behaviour/vehicles.md on an installed game. Holds no game data. The search for ramps is in ways.py.

python3 -P tools/vehicle-study/check_airboat.py "<folder that holds hl2>" [numbers] [model] [plank] [dam] [eyes] [looks] [lamp] [stands] [signals] [clips] [sounds] [letgo]
"""
import collections
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("combat-study", "sound-study", "model-study", "map-study", "physics-study")]
import moves  # noqa: E402
from anim import Skeleton, apply, matrices, multiply, skin  # noqa: E402
from bodies import cross, dot, from_planes, from_triangles, sub  # noqa: E402
from check_sounds import Sounds, keys, script  # noqa: E402
from gamefiles import Game, Map  # noqa: E402
from model import U, read_mdl, read_phy, read_vtx, read_vvd, text, triangles  # noqa: E402
from check_maps import Entity  # noqa: E402
from reasons import wave  # noqa: E402

MAPS = ["d1_canals_" + n for n in "05 06 07 08 09 10 11 12 13".split()] + ["d1_eli_01"]
BOAT = "models/airboat.mdl"
KILOGRAMS, INCH = 500, 0.0254
MPH = 17.6  # inches per second
TOP, COAST = 616, 60  # the buggy with gas, and what it loses in a second without: vehicles.md, 15.5


def turned(m):
    """Yaw from the nose (+Y of the model) and pitch upwards of the +X axis of a matrix"""
    return (math.degrees(math.atan2(m[1][0], m[0][0])) - 90 + 180) % 360 - 180, math.degrees(math.asin(max(-1, min(1, m[2][0]))))


def attachments(s, posed):
    count, at = U("<2i", s.d, 240)
    for p in range(at, at + 92 * count, 92):
        m = U("<12f", s.d, p + 12)
        yield text(s.d, p + U("<i", s.d, p)[0]), multiply(posed[U("<i", s.d, p + 8)[0]], (m[:4], m[4:8], m[8:]))


def numbers(game, maps):
    """The script of the vehicle and what follows from it if its numbers are taken literally"""
    top = dict(script(game, "scripts/vehicles/airboat.txt"))
    engine, body = keys(top["vehicle"])["engine"], keys(keys(top["vehicle"])["body"])
    e = keys(engine)
    print("body", body, "\nengine", e)
    speed = float(e["maxspeed"]) * MPH
    turn = float(e["maxrpm"]) * 2 * math.pi / 60
    gear = float(e["gear"]) * float(e["axleratio"])
    newtons = float(e["horsepower"]) * 745.7 / turn * gear / (10 * INCH)
    mass = float(body["massoverride"]) + 4 * 10
    print("top speed %.0f units/s; literally: push %.0f N, %.0f units/s2 for %.0f kg, speed at the highest turn %.0f units/s" % (speed, newtons, newtons / mass / INCH, mass, turn / gear * 10))
    own = re.findall(r"^(sk_\S*airboat\S*)\s+\"([^\"]*)", game.read("cfg/skill.cfg").decode("latin1"), re.M)
    print("skill.cfg", own)
    assert round(speed) == 598


def model(game, maps, path=BOAT):
    """Places of the seat, the gun, the doors and the body, the turning parts, the text of the model; what floats only for the boat"""
    s = Skeleton(game, path)
    d, sequences = s.d, {q["name"]: q for q in s.sequences}
    rest = matrices(s.bones, s.pose(moves.middle(s, sequences["idle"]), 0))
    for name, m in attachments(s, rest):
        print("  %-24s (%4.0f %4.0f %4.0f)" % (name, *(r[3] for r in m)))
    count, at = U("<2i", d, 300)
    print("pose parameters", [(text(d, p + U("<i", d, p)[0]),) + U("<2f", d, p + 8) for p in range(at, at + 20 * count, 20)])
    count, at = U("<2i", d, 232)
    print("parts", [(text(d, p + U("<i", d, p)[0]), U("<i", d, p + 4)[0]) for p in range(at, at + 16 * count, 16)])
    at, length = U("<2i", d, 312)
    print("text", re.sub(rb"\s+", b" ", d[at : at + length - 1]).decode())
    for name, q in sequences.items():
        if name.startswith(("enter", "exit")):
            a = moves.middle(s, q)
            ends = [dict(attachments(s, matrices(s.bones, s.pose(a, f))))["vehicle_driver_eyes"] for f in (0, a["frames"] - 1)]
            print("  %-8s %.2f s eyes (%.0f %.0f %.0f) -> (%.0f %.0f %.0f)" % (name, moves.seconds(a), *(r[3] for m in ends for r in m)))
    count, at = U("<2i", d, 172)
    for p in range(at, at + 12 * count, 12):
        name, n, first = U("<3i", d, p)
        for b in range(p + first, p + first + 68 * n, 68):
            bone, group = U("<2i", d, b)
            corners = [apply(rest[bone], (x, y, z)) for x in U("<f8xf", d, b + 8) for y in U("<f8xf", d, b + 12) for z in U("<f8xf", d, b + 16)]
            print("  box %-10s %d from (%.0f %.0f %.0f) to (%.0f %.0f %.0f)" % (text(d, p + name), group, *(min(c[i] for c in corners) for i in range(3)), *(max(c[i] for c in corners) for i in range(3))))
    phy = read_phy(game.read(path[:-3] + "phy"))
    shapes = [from_triangles(p) for p in phy["pieces"]]
    print("body:", re.sub(r"\s+", " ", phy["text"]))
    for b in shapes:
        print("  piece from (%.0f %.0f %.0f) to (%.0f %.0f %.0f)" % (*b.low, *b.high))
    if path != BOAT:
        return
    hull = min(shapes, key=lambda b: b.low[2])
    planes = [(*n, max(sum(n[i] * p[i] for i in range(3)) for p in hull.points)) for n in hull.normals]
    need, held, z = KILOGRAMS / 1000 / INCH**3, 0, 0
    while held < need:
        for x in range(-44, 45, 2):
            low, high = -1e9, 1e9
            for a, b, c, o in planes:
                left = o - a * x - c * (z + 0.05)
                if abs(b) < 1e-6:
                    high = high if left >= 0 else -1e9
                elif b > 0:
                    high = min(high, left / b)
                else:
                    low = max(low, left / b)
            held += max(0, high - low) * 2 * 0.1
        z += 0.1
    print("%d kg of water of 1000 kg/m3 are pushed aside at a draught of %.1f units" % (KILOGRAMS, z))


def column(m, x, y, top, far=400):
    """(water, floor) under a point, by the leaves of the map; ground of displacements is not in them"""
    water = None
    for k in range(far * 4):
        z = top - k / 4
        contents = U("<i", m.data, m.lumps[10][0] + 32 * m.leaf((x, y, z))[0])[0]
        if contents & 0x30 and water is None:
            water = z
        if contents & 1:
            return water, z
    return water, None


def hulls(m, model):
    """The brushes of a model of the map as shapes"""
    planes = [U("<4f", m.data, p) for p in range(m.lumps[1][0], sum(m.lumps[1][:2]), 20)]
    todo, found = [U("<i", m.data, m.lumps[14][0] + 48 * model + 36)[0]], set()
    while todo:
        node = todo.pop()
        if node < 0:
            first, n = U("<2H", m.data, m.lumps[10][0] + 32 * (-1 - node) + 24)
            found.update(U("<%dH" % n, m.data, m.lumps[17][0] + 2 * first))
        else:
            todo += U("<2i", m.data, m.lumps[5][0] + 32 * node + 4)
    for b in sorted(found):
        first, n, contents = U("<3i", m.data, m.lumps[18][0] + 12 * b)
        sides = [U("<HhhBB", m.data, m.lumps[19][0] + 8 * s) for s in range(first, first + n)]
        if contents & 1 and (shape := from_planes([planes[s[0]] for s in sides if not s[3]])):
            yield shape


def clears(speed, slope, gap, rise, gravity, push=400, top=598, step=0.002):
    """Does the raised tip of the nose get over the wall: vehicles.md, 7.3 and 7.5. The boat leaves the edge with the middle of its mass, and lies level once its rear is off it"""
    y, z, v, w, tilt, turn, time = 0, 0, speed * math.cos(slope), speed * math.sin(slope), slope, 0, 0
    while y + 64.5 * math.cos(tilt) - 15 * math.sin(tilt) < gap:      # the tip is 69.5 ahead of the origin and 5 above it, the middle of the mass 5 ahead and 10 below
        c, s = math.cos(tilt), math.sin(tilt)
        along, off = v * c + w * s, w * c - v * s
        along = max(along, min(top, along + push * step))
        v, w = along * c - off * s, along * s + off * c - gravity * step
        if time * speed > 62:
            turn += (-tilt * 64 - turn * 16) * step
            tilt += turn * step
        y, z, time = y + v * step, z + w * step, time + step
    start = 10 * math.cos(slope)      # the middle of the mass is below the floats
    return z - start + 64.5 * math.sin(tilt) + 15 * math.cos(tilt) > rise


def plank(game, maps):
    """The plank of 06: the planks, the wedge for vehicles above them, the wall behind, and how fast the boat has to leave the wedge"""
    m, entities = maps["d1_canals_06"]
    board = next(e for e in entities if e.name == "canals_physbox_teeterbridge01")
    wedge = next(e for e in entities if e.kind == "func_vehicleclip" and e.keys.get("parentname") == board.keys["targetname"])
    lie = [s.moved(((1, 0, 0), (0, 1, 0), (0, 0, 1)), board.point()) for s in hulls(m, int(board.keys["model"][1:]))]
    lie = sorted((s for s in lie if round(s.high[0] - s.low[0]) == 184 and 100 < s.high[1] - s.low[1] < 120 and s.low[2] > -460), key=lambda s: s.low[1])
    ramp = max(hulls(m, int(wedge.keys["model"][1:])), key=lambda s: s.high[2])
    (y, z), (end, top) = (ramp.low[1], ramp.low[2]), (ramp.high[1], ramp.high[2])
    slope = math.atan2(top - z, end - y)
    for s in lie:
        a, b = (max((p for p in s.points if abs(p[1] - q) < 1), key=lambda p: p[2]) for q in (s.low[1], s.high[1]))
        print("  plank from y %.0f to %.0f, its top %.0f to %.0f; the wedge is %.0f and %.0f above it" % (a[1], b[1], a[2], b[2], *(z + (p[1] - y) * math.tan(slope) - p[2] for p in (a, b))))
    wall = min((s for s in hulls(m, 0) if s.low[0] < 112 < s.high[0] and end < s.low[1] < end + 600 and s.high[2] == -256), key=lambda s: s.low[1])
    print("  wedge from y %.0f, %.0f to %.0f, %.0f: %.1f degrees; wall from y %.0f, top %.0f: %.0f farther and %.0f higher" % (y, z, end, top, math.degrees(slope), wall.low[1], wall.high[2], wall.low[1] - end, wall.high[2] - top))
    axis = [float(v) for v in next(e for e in entities if e.name == "canals_hinge_teeterbridge01").keys["hingeaxis"].split()]
    for sinks in 0, 2.1, 2.9:      # pieces.py, board: as drawn, on four barrels, on three
        c, s = math.cos(math.radians(sinks)), math.sin(math.radians(sinks))
        a, b = end - axis[1], top - axis[2]
        gap, rise = wall.low[1] - axis[1] - a * c - b * s, wall.high[2] - axis[2] - b * c + a * s
        need = {g: next((v for v in range(300, 1200, 5) if clears(v, slope - math.radians(sinks), gap, rise, g)), None) for g in (600, 700)}
        print("  turned down by %.1f degrees: %.0f to go, %.0f up, slope %.1f; to be left with %s units a second at gravity 600 and %s at 700" % (sinks, gap, rise, math.degrees(slope) - sinks, need[600], need[700]))
    assert (round(end), round(wall.low[1]), round(wall.high[2] - top)) == (5168, 5568, 32)


def dam(game, maps):
    """Which push in the air opens the two jumps that 400 and the limit of 598 leave closed: the sluice of 13 and the plank of 06 on barrels. vehicles.md, 6.1 and 7.3"""
    m, entities = maps["d1_canals_13"]
    ramp, gate = (next(e for e in entities if e.kind == kind and keep(e)) for kind, keep in (("func_vehicleclip", lambda e: e.keys["model"] == "*6"), ("func_movelinear", lambda e: e.name == "canals_door_sluice01")))
    clip, door = max(hulls(m, int(ramp.keys["model"][1:])), key=lambda s: s.high[2]), [s.moved(((1, 0, 0), (0, 1, 0), (0, 0, 1)), gate.point()) for s in hulls(m, int(gate.keys["model"][1:]))]
    slope = max(math.acos(n[2]) for n in clip.normals if 0.9 < n[2] < 0.999)
    gap, rise = clip.low[1] - max(s.high[1] for s in door), min(s.low[2] for s in door) - clip.high[2]
    print("  13: the wedge rises %.1f degrees; the sill is %.0f farther and %.0f lower" % (math.degrees(slope), gap, -rise))
    cases = [("13, the sluice", slope, gap, rise), ("06, on four barrels", math.radians(20.3), 394, 46), ("06, on three", math.radians(19.5), 392, 51)]
    for name, angle, way, up in cases:
        for gravity in 600, 700:
            speed = {push: next((v for v in range(200, 1600, 5) if clears(v, angle, way, up, gravity, push, top)), None) for push, top in ((400, 598), (996, 1200))}
            print("  %s, gravity %d: has to leave with %s units a second at a push of 400 up to 598, with %s at 996 up to 1200" % (name, gravity, speed[400], speed[996]))
            assert speed[400] > 598 and speed[996] < 598


def apart(p, corners):
    """From a point to a triangle: the nearest place is a corner, on an edge or inside"""
    a, b, c = corners
    ab, ac = sub(b, a), sub(c, a)
    d1, d2, d3, d4, d5, d6 = (dot(e, sub(p, q)) for q in (a, b, c) for e in (ab, ac))
    va, vb, vc = d3 * d6 - d5 * d4, d5 * d2 - d1 * d6, d1 * d4 - d3 * d2
    if d1 <= 0 and d2 <= 0:
        v, w = 0, 0
    elif d3 >= 0 and d4 <= d3:
        v, w = 1, 0
    elif d6 >= 0 and d5 <= d6:
        v, w = 0, 1
    elif vc <= 0 <= d1 and d3 <= 0:
        v, w = d1 / (d1 - d3), 0
    elif vb <= 0 <= d2 and d6 <= 0:
        v, w = 0, d2 / (d2 - d6)
    elif va <= 0 and d4 >= d3 and d5 >= d6:
        w = (d4 - d3) / (d4 - d3 + d5 - d6)
        v = 1 - w
    else:
        whole = va + vb + vc
        v, w = (vb / whole, vc / whole) if whole else (0, 0)
    return math.dist(p, [a[k] + v * ab[k] + w * ac[k] for k in range(3)])


def stood(game, path):
    """The named points and the triangles of a vehicle that stands still"""
    s = Skeleton(game, path)
    rest = matrices(s.bones, s.pose(moves.middle(s, next(q for q in s.sequences if q["name"] == "idle")), 0))
    mdl, vvd, vtx = read_mdl(s.d), read_vvd(game.read(path[:-3] + "vvd")), read_vtx(game.read(path[:-3] + "dx90.vtx"))
    places = skin(s.bones, rest, vvd["vertices"], vvd["weights"])
    shape = [[places[j][:3] for j in corners[i : i + 3]] for _, corners in triangles(mdl, vvd, vtx) for i in range(0, len(corners), 3)]
    return {k: [r[3] for r in m] for k, m in attachments(s, rest)}, shape


def hides(corners, eye, there):
    """Does a triangle stand between two points"""
    a, d = corners[0], sub(there, eye)
    e, f, s = sub(corners[1], a), sub(corners[2], a), sub(eye, a)
    p, q = cross(d, f), cross(s, e)
    size = dot(e, p)
    if abs(size) < 1e-9:
        return False
    u, v, t = dot(s, p) / size, dot(d, q) / size, dot(f, q) / size
    return u >= 0 and v >= 0 and u + v <= 1 and 0 < t < 1


def lamp(game, maps):
    """What of the flat road in front of the lamp the driver sees, and how much light falls there: vehicles.md, 15.9"""
    picture = [(0, 250), (0.4, 246), (0.5, 205), (0.6, 165), (0.7, 105), (0.8, 47), (0.9, 23), (1, 0)]      # flashlight-zoom.md, 1.2
    for path, name in (BOAT, "vehicle_headlight"), ("models/buggy.mdl", "headlight"):
        named, shape = stood(game, path)
        eye, (_, front, high) = named["vehicle_driver_eyes"], named[name]
        print("  %s: eyes %s, lamp %d ahead of them and %d high" % (path, [round(v) for v in eye], front - eye[1], high))
        seen = {}
        for far in (100, 140, 180, 220, 260, 300, 340, 387, 500, 700, 900):
            spots = [(x, front + far, 0) for x in range(-150, 151, 10)]
            seen[far] = sum(not any(hides(t, eye, spot) for t in shape) for spot in spots) / len(spots)
            way = math.hypot(far, high)
            share = min(1, high / far / math.tan(math.radians(25)))      # from the middle of the picture to its edge
            (a, low), (b, up) = next((p, q) for p, q in zip(picture, picture[1:]) if p[0] <= share <= q[0])
            bright = ((low + (up - low) * (share - a) / (b - a)) / 255) ** 2.2 * min(1, 128 / way) * min(1, (1024 - way) / 256)
            print("    %4d ahead of the lamp: seen %3d%%; light %.3f as the flashlight, %.3f with the slant made 10 times weaker" % (far, 100 * seen[far], bright * high / way, bright * min(1, 10 * high / way)))
        assert seen[300] > 0.85 and all(seen[f] == 1 for f in seen if f >= 340), seen


def eyes(game, maps):
    """How far the eyes of the driver may be above or below their place: vehicles.md, 4.3. What the way asks for, and what the model leaves"""
    rate = 3 / 0.1      # nearly all of it within 0.1 s, first the speed and then the place: the greatest lag after a sudden change of speed is change / (e x rate)
    for what, change in ("from flat water at 598 up 37 degrees, the steepest slope of 6.1", 598 * math.sin(math.radians(37))), ("a fall of 740 at gravity 700 that ends at once", math.sqrt(2 * 700 * 740)):
        print("  %s: %.0f units/s, the eyes lag %.1f" % (what, change, change / (math.e * rate)))
    named, shape = stood(game, BOAT)
    x, y, z = named["vehicle_driver_eyes"]
    high = math.tan(math.radians(59.8 / 2))
    corner = 2 * math.sqrt(1 + high**2 + (high * 64 / 27) ** 2)      # nothing is drawn closer than 2 ahead; this is the corner of that plane on a screen of 21:9
    shape = [t for t in shape if min(math.dist((x, y), p[:2]) for p in t) < 40]
    free = {}
    for way in 1, -1:
        free[way] = next(k for k in range(1, 60) if min(apart((x, y, z + way * k), t) for t in shape) < corner) - 1
    print("  the corner of the picture is %.1f from the eyes; the model stays outside it up to %d above and %d below the place of the eyes" % (corner, free[1], free[-1]))
    assert (free[1], free[-1]) == (5, 21), free


def looks(game, maps):
    """Where the eyes of the driver look while he gets in, in degrees around the boat and the buggy; 90 is along the nose: vehicles.md, 4.1 and 15.4"""
    for path in BOAT, "models/buggy.mdl":
        s = Skeleton(game, path)
        for q in s.sequences:
            if q["name"].startswith("enter"):
                a = s.animations[q["animations"][0]]
                ways = [dict(attachments(s, matrices(s.bones, s.pose(a, round((a["frames"] - 1) * k / 4)))))["vehicle_driver_eyes"] for k in range(5)]
                around = [round(math.degrees(math.atan2(m[1][0], m[0][0]))) for m in ways]
                print("  %s %s %.2f s: %s" % (path, q["name"], moves.seconds(a), around))
                assert around[-1] == 90


def stands(game, maps):
    """Where the boat stands, how it gets there, and what carries it to the next map"""
    for name in MAPS:
        m, entities = maps[name]
        (e,) = [e for e in entities if e.kind == "prop_vehicle_airboat"]
        (made,) = [t for t in entities if t.kind == "point_template" and e.name in (v.lower() for v in t.keys.values())]
        # An env_entity_maker puts the template at its own place, so the boat moves with it
        by = [t for t in entities if t.kind == "env_entity_maker" and t.keys.get("entitytemplate", "").lower() == made.name]
        assert len(by) < 2 and all(t.keys.get("angles", "0 0 0") == "0 0 0" for t in by)
        shift = [a - b for a, b in zip(by[0].point(), made.point())] if by else [0, 0, 0]
        x, y, z = (a + b for a, b in zip(e.point(), shift))
        water, floor = column(m, x, y, z + 60)
        makers = [made.name] + ["%s, moved by %s" % (t.name, " ".join("%.1f" % v for v in shift)) for t in by]
        print("%s (%.0f %.0f %.0f) nose to %d degrees, gun %s, over water %s, over the floor %.1f, made by %s" % (
            name, x, y, z, (float(e.keys["angles"].split()[1]) + 90) % 360, e.keys.get("enablegun", 0), None if water is None else round(z - water, 1), z - floor, makers))
        for t in entities:
            if t.kind == "trigger_changelevel" and t.keys["map"].lower() != name and not (t.flags & 2 and not t.name):
                volumes = sum(v.kind == "trigger_transition" and v.name == t.keys["landmark"].lower() for v in entities)
                print("    to %s by %s, volumes that carry things: %d" % (t.keys["map"], t.keys["landmark"], volumes))


def signals(game, maps):
    """Everything that names the boat, asks for its class, or for a player in or out of a vehicle"""
    for name in MAPS:
        entities = maps[name][1]
        filters = {e.name for e in entities if e.kind.startswith("filter") and ("airboat" in e.keys.get("filterclass", "") or "airboat" in e.keys.get("filtername", "").lower())}
        print(name)
        for i, e in enumerate(entities):
            asks = e.kind.startswith("trigger") and (e.flags & (32 | 512) or e.keys.get("filtername", "").lower() in filters)
            told = [o for o in e.out if "airboat" in o[1].lower() + o[3].lower() or e.kind == "prop_vehicle_airboat"]
            if asks or told:
                print("  #%d %s %s flags %d %s" % (i, e.kind, e.name, e.flags, e.keys.get("filtername", "")), *("\n      " + ",".join(o) for o in told or e.out[:4]))


def clips(game, maps):
    """How often a clip for vehicles repeats a clip for the player: then the second does not stop the boat"""
    total = collections.Counter()
    for name in MAPS:
        m, entities = maps[name]
        planes = [U("<4f", m.data, p) for p in range(m.lumps[1][0], sum(m.lumps[1][:2]), 20)]
        brushes = [U("<3i", m.data, p) for p in range(m.lumps[18][0], sum(m.lumps[18][:2]), 12)]

        def sizes(number):
            low, high = [0] * 3, [0] * 3
            for side in range(brushes[number][0], sum(brushes[number][:2])):
                p = planes[U("<H", m.data, m.lumps[19][0] + 8 * side)[0]]
                for k in range(3):
                    if p[k] > 0.9999:
                        high[k] = round(p[3])
                    elif p[k] < -0.9999:
                        low[k] = -round(p[3])
            return tuple(low + high)

        def of(model):
            todo, found = [U("<i", m.data, m.lumps[14][0] + 48 * model + 36)[0]], set()
            while todo:
                node = todo.pop()
                if node < 0:
                    first, n = U("<2H", m.data, m.lumps[10][0] + 32 * (-1 - node) + 24)
                    found.update(U("<%dH" % n, m.data, m.lumps[17][0] + 2 * first))
                else:
                    todo += U("<2i", m.data, m.lumps[5][0] + 32 * node + 4)
            return found

        player = {sizes(b) for b in of(0) if brushes[b][2] & 0x10000}
        own = [sizes(b) for e in entities if e.kind == "func_vehicleclip" for b in of(int(e.keys["model"][1:]))]
        same = sum(b in player for b in own)
        total.update(own=len(own), same=same)
        print("%s: %d objects, %d brushes, of them the same as a clip for the player %d; with a name: %s" % (
            name, sum(e.kind == "func_vehicleclip" for e in entities), len(own), same, [e.name for e in entities if e.kind == "func_vehicleclip" and e.name]))
    print("all", dict(total))


def sounds(game, maps):
    """Entries of the boat and whether their files are there"""
    known = Sounds(game)
    for name, body in script(game, "scripts/game_sounds_vehicles.txt"):
        if name.lower().startswith("airboat"):
            body = keys(body)
            files = [body["wave"]] if "wave" in body else [w for _, w in body["rndwave"]]
            print("  %-28s volume %-9s pitch %-10s level %-15s missing %s" % (
                name, body["volume"], body.get("pitch"), body["soundlevel"], [f for f in files if game.read("sound/" + f.lstrip("*#)")) is None]))
    print([(n, known.state(n)) for n in ("ATV_impact_medium", "ATV_impact_heavy", "NPC_MetroPolice.HitByVehicle")])


def letgo(game, maps):
    """The two recordings of the buggy without gas: when each of them gets as quiet as the idle engine, and from which speed the buggy rolls that long: vehicles.md, 15.9"""
    loud = {}
    for name in "idle_loop1", "throttle_off_slow_loop2", "throttle_off_fast_loop1":
        rate, x = wave(game, "sound/vehicles/v8/v8_%s.wav" % name)
        n = rate // 50
        loud[name] = [math.sqrt(sum(v * v for v in x[i : i + n]) / n) for i in range(0, len(x) - n, n)]
    idle, slow, fast = loud.values()
    idle = sum(idle) / len(idle)
    shift = min(range(130), key=lambda k: sum((u - v) ** 2 for u, v in zip(slow[60:400], fast[60 + k :]))) / 50
    quiet = [max(i for i in range(len(x) - 25) if sum(x[i : i + 25]) / 25 > 1.2 * idle) / 50 for x in (slow, fast)]
    middle = sum(quiet) / 2 * COAST
    print("  the fast one is the slow one %.2f s later; idle from %.1f and %.1f s, that is a roll from %.0f and %.0f units/s; the middle %.0f is %.2f of %d" % (
        shift, *quiet, *(q * COAST for q in quiet), middle, middle / TOP, TOP))
    print("  the last half second of a roll begins at %.0f units/s, %.3f of %d" % (COAST / 2, COAST / 2 / TOP, TOP))
    assert abs(shift - 1.6) < 0.05 and abs(quiet[1] - quiet[0] - shift) < 0.1 and abs(middle / TOP - 0.52) < 0.02


def nose(maps):
    """The nose is +Y: on 11 the sparks of the welding stand where the gun of the teleported boat then is"""
    entities = {e.name: e for e in maps["d1_canals_11"][1]}
    (x, y, _), (u, v, _) = entities["teleport_guncave_airboat"].point(), entities["sprite_labvort_beam2"].point()
    angle = math.radians(float(entities["teleport_guncave_airboat"].keys["angles"].split()[1]))
    side, ahead = 30.1, 31.8  # attachment `gun`
    gun = x + side * math.cos(angle) - ahead * math.sin(angle), y + side * math.sin(angle) + ahead * math.cos(angle)
    print("gun on 11 at (%.0f %.0f), the spark at (%.0f %.0f)" % (*gun, u, v))
    assert math.dist(gun, (u, v)) < 6


class Maps(dict):
    def __init__(self, game):
        self.game = game

    def __missing__(self, name):
        m = Map(self.game, "maps/%s.bsp" % name)
        body = m.data[m.lumps[0][0] : sum(m.lumps[0][:2])].decode("latin1")
        self[name] = m, [Entity(t) for t in re.findall(r"\{(.*?)\n\}", body, re.S)]
        return self[name]


def main(root, *wanted):
    game = Game(root)
    maps = Maps(game)
    nose(maps)
    for part in (numbers, model, plank, dam, eyes, looks, lamp, stands, signals, clips, sounds, letgo):
        if not wanted or part.__name__ in wanted:
            print("==", part.__name__)
            part(game, maps)


if __name__ == "__main__":
    main(*sys.argv[1:])
