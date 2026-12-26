"""Repeats the numbers about the buggy and the crane in docs/behaviour/vehicles.md, 15. Holds no game data.

python3 -P tools/vehicle-study/buggy.py "<folder that holds hl2>" [numbers] [model] [parts] [ride] [leaps] [stands] [crane] [sounds] [jolts] [cliffs] [swing]      20 seconds
"""
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("acting-study", "combat-study", "sound-study", "model-study", "map-study", "physics-study")]
import check_airboat as boat  # noqa: E402
from anim import Skeleton, matrices  # noqa: E402
from bodies import Scene  # noqa: E402
from check_maps import load  # noqa: E402
from check_sounds import keys, script  # noqa: E402
from gamefiles import Game  # noqa: E402
from gestures import after  # noqa: E402
from model import U  # noqa: E402
from onfoot import CELL, columns  # noqa: E402
from ways import speed_for  # noqa: E402

BUGGY, CRANE = "models/buggy.mdl", "models/cranes/crane_docks.mdl"
SCRIPT = "scripts/vehicles/jeep_test.txt"


def numbers(game, maps):
    top = dict(script(game, SCRIPT))
    body, engine = (keys(keys(top["vehicle"])[k]) for k in ("body", "engine"))
    boost = keys(engine["boost"])
    print("body", body, "\nengine", {k: v for k, v in engine.items() if k != "boost"}, "\nboost", boost)
    print("steering", keys(keys(top["vehicle"])["steering"]))
    speeds = [float(v) * boat.MPH for v in (engine["maxspeed"], engine["maxreversespeed"], boost["maxspeed"])]
    print("units/s: ahead %.0f, back %.0f, boost %.0f" % tuple(speeds))
    assert [round(v) for v in speeds] == [616, 246, 880]


def ride(game, maps):
    """What follows from the engine and the steering if their numbers are taken literally: section 15.5"""
    top = dict(script(game, SCRIPT))
    vehicle = keys(top["vehicle"])
    engine, steering, rear = keys(vehicle["engine"]), keys(vehicle["steering"]), 22
    gears = [float(v) for k, v in vehicle["engine"] if k.lower() == "gear"]
    shares = [float(keys(body)["max_speed"]) for name, body in top["vehicle_sounds"] if name.lower() == "gear"][:4] + [1.0]
    turn = float(engine["horsepower"]) * 745.7 / (float(engine["maxrpm"]) * 2 * math.pi / 60)
    v = t = x = 0
    for gear, share in zip(gears, shares):
        push, end = turn * gear * float(engine["axleratio"]) / (rear * boat.INCH) / 1400 / boat.INCH, share * 616
        t, x, v = t + (end - v) / push, x + (end * end - v * v) / (2 * push), end
        print("gear %.2f: %.0f units/s2 up to %.0f units/s, after %.1f s and %.0f units" % (gear, push, end, t, x))
    assert 2.6 < t < 2.9
    for name, speed in (("degreesslow", 246), ("degreesfast", 352), ("degreesfast", 616), ("degreesboost", 880)):
        radius = 135 / math.tan(math.radians(float(steering[name])))
        print("%s at %d: circle of %.0f, needs %.0f units/s2 sideways; tyres hold %.0f at gravity 600" % (name, speed, radius, speed * speed / radius, (1.337 + 0.8) / 2 * 600))


def posed(s, name, cell):
    """The rest pose with one cell of an additive sequence on it"""
    sequences = {q["name"]: q for q in s.sequences}
    pose = {i: (b["quat"], b["place"]) for i, b in enumerate(s.bones)}
    pose.update(s.pose(boat.moves.middle(s, sequences["idle"]), 0))
    q = sequences[name]
    for i, (turn, place) in s.pose(s.animations[q["animations"][cell]], 0).items():
        pose[i] = (after(pose[i][0], turn), tuple(a + b for a, b in zip(pose[i][1], place))) if q["flags"] & 4 else (turn, place)
    return matrices(s.bones, pose)


def parts(game, maps):
    """How far the turning parts go: signs and sizes of the pose parameters"""
    s = Skeleton(game, BUGGY)
    bone = {b["name"].split(".")[-1]: i for i, b in enumerate(s.bones)}
    for wheel, name in (("Wheel_FL_Rotate", "wheel_fl_suspension"), ("Wheel_RL", "wheel_rl_suspension")):
        print(name, "middle of the wheel at height", [round(posed(s, name, k)[bone[wheel]][2][3], 1) for k in (0, 1)])
    ahead = lambda m: math.degrees(math.atan2(m[1][0], m[0][0]))
    print("turning: the front wheel is turned to the left by", [round(ahead(posed(s, "turning", k)[bone["Wheel_FL_Turn"]])) for k in (0, 1)], "for -1 and 1")
    for k, asked in ((0, (-120, -60)), (2, (120, -60)), (4, (0, 0)), (8, (120, 60))):
        left, up = boat.turned(posed(s, "aim_all", k)[bone["Gun"]])
        print("aim_all: yaw %d, pitch %d: the gun looks %.0f to the left, %.0f up" % (*asked, left, up))
        assert abs(up) > 80 or round(left) == -asked[0] and round(up) == asked[1]


def model(game, maps):
    boat.model(game, maps, BUGGY)


def leaps(game, maps):
    """The ramps that the maps put under the buggy, and the speed that carries its middle, or its front wheels, over the gap"""
    for name, side, along, landing in (("d2_coast_01", -1, 0, (-8660, 1024)), ("d2_coast_04", 1, 1, (1250, 928))):
        m, entities = maps[name]
        clip = next(e for e in entities if e.name == "vclip_jump_extra")
        number, s = int(clip.keys["model"][1:]), Scene(game, m, [], {})
        low, high = (lambda b: (b[:3], b[3:]))(U("<6f", m.data, m.lumps[14][0] + 48 * number))
        edge = (low, high)[side > 0][along]
        ups = [s.planes[side_of[0]][2] for b in s.brushes_of(number) for side_of in s.sides[s.brushes[b][0] : sum(s.brushes[b][:2])]]
        slope = math.degrees(math.acos(min(z for z in ups if z > 0.2)))
        gap, rise = abs(landing[0] - edge), landing[1] - high[2]
        asks = [e.keys["comparevalue"] for e in entities if e.kind == "logic_compare" and "jump" in e.name]
        print("%s: ramp to %.0f at %.0f, the ground behind the gap begins at %d: gap %.0f, %.0f lower; the map helps from %s units/s" % (name, high[2], edge, landing[0], gap, -rise, asks))
        for gravity in (600, 900):
            print("    ramp of %.1f degrees, gravity %d: %.0f units/s for the middle, %.0f for the front wheels" % (slope, gravity, *(speed_for(gap - k, rise, slope, gravity) for k in (0, 43))))


def stands(game, maps):
    """Where a buggy stands, who makes it, which ways to other maps have a volume that carries it"""
    for name, (m, entities) in sorted(maps.items()):
        for i, e in enumerate(entities):
            if e.kind == "prop_vehicle_jeep" and e.keys["vehiclescript"].lower() == SCRIPT and e.keys.get("vehiclelocked") != "1":
                makers = [t.name for t in entities if t.kind == "point_template" and e.name in (v.lower() for v in t.keys.values())]
                print("%s #%d (%d %d %d) nose to %d, made by %s" % (name, i, *e.point(), (float(e.keys["angles"].split()[1]) + 90) % 360, makers))
                marks = {t.keys["landmark"].lower() for t in entities if t.kind == "trigger_changelevel"}
                print("    marks", sorted(marks), "with a volume", sorted(marks & {t.name for t in entities if t.kind == "trigger_transition"}))


def crane(game, maps):
    s = Skeleton(game, CRANE)
    for k in (0, 1):
        tip = dict(boat.attachments(s, posed(s, "armextension", k)))["cable_tip"]
        print("arm at %d: tip of the cable (%.0f %.0f %.0f), %.0f from the axis" % (2 * k, *(r[3] for r in tip), math.hypot(tip[0][3], tip[1][3])))
    for name in ("d2_coast_01", "d2_coast_04"):
        for i, e in enumerate(maps[name][1]):
            if e.kind in ("prop_vehicle_crane", "phys_magnet"):
                print(name, "#%d" % i, e.kind, "(%d %d %d)" % tuple(e.point()), "bits", e.flags, {k: v for k, v in e.keys.items() if k in ("angles", "massscale", "maxobjects", "forcelimit", "overridescript", "magnetname")})


def sounds(game, maps):
    t = keys(dict(script(game, SCRIPT))["vehicle_sounds"])
    print({k: v for k, v in t.items() if k.startswith("skid")})
    for name, body in dict(script(game, SCRIPT))["vehicle_sounds"]:
        if name.lower() in ("gear", "state", "crashsound"):
            print("  ", name, keys(body))


def jolted(push, lever, count, speed, seconds=3.0, step=0.002):
    """Nobody steers: every second one of `count` mines gives the buggy `push` to the side, `lever` ahead of the middle of its mass.
    Returns how far it has left its line at the end, the largest angle of a wheel to its way and the largest turn of the nose, in degrees. The grip is that of 15.5"""
    axles, square = (73, -62), 3100      # from the middle of its mass; its square radius of inertia around the vertical, from the box 172 × 84 of its hull
    shares = [abs(axles[1 - k]) / (axles[0] - axles[1]) for k in (0, 1)]
    aside = turn = nose = away = slip = turned = 0.0
    for n in range(round(seconds / step)):
        if n % round(1 / step) == 0 and n * step < count:
            aside, turn = aside + push, turn + push * lever / square
        forces = []
        for at, share in zip(axles, shares):
            across = aside + turn * at
            angle = abs(math.degrees(math.atan2(across, speed)))
            grip = 1.07 - 0.57 * min(1, max(0, (angle - 11) / 7))
            forces.append(-math.copysign(min(grip * 700 * share, abs(across) / step * share / 2), across))
            slip = max(slip, angle)
        aside += (sum(forces) - turn * speed) * step
        turn += sum(f * at for f, at in zip(forces, axles)) / square * step
        nose += turn * step
        away += (speed * math.sin(nose) + aside * math.cos(nose)) * step
        turned = max(turned, abs(math.degrees(nose)))
    return away, slip, turned


def jolts(game, maps):
    """How hard a rollermine may push: enemies.md, 17. One must not be dangerous, three have to be"""
    for push in (30, 40, 50, 75, 150):
        spun = [(speed, lever) for speed in (246, 352, 616, 880) for lever in range(-78, 95, 4) if jolted(push, lever, 1, speed)[2] > 45]
        shown = {lever: "%.0f, wheels %.0f; three %.0f" % (*map(abs, jolted(push, lever, 1, 616)[:2]), abs(jolted(push, lever, 3, 616)[0])) for lever in (-78, -40, 0, 47, 94)}
        print("  %3d a second: one spins it in %d of 176 cases; at 616 it leaves its line in 3 s by, at the lever: %s" % (push, len(spun), shown))
        edge = {lever: next((s for s in range(1, 12) if abs(jolted(push, lever, s, 616, s)[0]) > 235), None) for lever in shown}
        print("      one every second from now on: seconds until it is 235 aside", edge)
        assert push != 40 or not spun and max(abs(jolted(push, lever, 1, 616)[0]) for lever in range(-78, 95, 4)) < 213


def cliffs(game, maps):
    """How wide the road is where the mines of d2_coast_05 lie: from the wall to the brink"""
    c = columns(game, "d2_coast_05")
    for i, e in enumerate(maps["d2_coast_05"][1]):
        if e.kind != "npc_rollermine":
            continue
        x, y, z = e.point()
        ends = []
        for k in range(24):
            way, floor = (math.cos(math.radians(15 * k)), math.sin(math.radians(15 * k))), z
            for far in range(0, 1600, CELL):
                found = [s[0] for s in c.spaces((int((x + way[0] * far) // CELL), int((y + way[1] * far) // CELL))) if s[0] <= floor + 60]
                if not found or far and max(found) > floor + 40 or max(found) < floor - 150:
                    ends.append((far, k, "brink" if found and max(found) < floor - 150 else "wall"))
                    break
                floor = max(found)
        brink = min((f, k) for f, k, what in ends if what == "brink")
        wall = min((f for f, k, what in ends if what == "wall" and abs((k - brink[1]) % 24 - 12) <= 2), default=None)
        print("  #%d (%d %d): %d to the brink, on the other side %s to the wall" % (i, x, y, brink[0], wall))


def swung(reach, damping, turn=25, ramp=0.5, hold=4, rope=428, step=0.002):
    """The magnet on its rope while the crane turns for `hold` seconds and stops: the largest angle of the rope, and how long after that it is still 30 units off.
    `damping`: the share of its speed relative to the tip of the arm that it loses in a second"""
    angle = pace = widest = last = 0.0
    place, speed = [0.0, reach, -rope], [0.0, 0.0, 0.0]
    for n in range(round(40 / step)):
        t = n * step
        most = math.radians(turn) / ramp * step
        pace += max(-most, min(most, (math.radians(turn) if t < hold else 0) - pace))
        angle += pace * step
        tip, goes = (reach * math.sin(angle), reach * math.cos(angle), 0), (pace * reach * math.cos(angle), -pace * reach * math.sin(angle), 0)
        speed = [v - (700 * step if k == 2 else 0) - damping * (v - g) * step for k, (v, g) in enumerate(zip(speed, goes))]
        place = [p + v * step for p, v in zip(place, speed)]
        way = [p - a for p, a in zip(place, tip)]
        far = math.hypot(*way)
        if far > rope:      # it pulls and never pushes
            way = [w / far for w in way]
            place = [a + w * rope for a, w in zip(tip, way)]
            out = max(0, sum((v - g) * w for v, g, w in zip(speed, goes, way)))
            speed = [v - out * w for v, w in zip(speed, way)]
        aside = math.dist(place[:2], tip[:2])
        widest = max(widest, math.degrees(math.atan2(aside, -place[2])))
        last = t - hold if t > hold and aside > 30 else last
    return widest, last


def swing(game, maps):
    """How the magnet of the crane swings: vehicles.md, 15.10"""
    print("  a full swing takes %.1f s, critical damping is %.2f" % (2 * math.pi * math.sqrt(428 / 700), 2 * math.sqrt(700 / 428)))
    for reach in (703, 1306):
        for damping in (0.2, 0.6, 1.2, 2.5):
            print("  arm %d, damping %.1f: up to %.0f degrees, still 30 off for %.1f s after the stop" % (reach, damping, *swung(reach, damping)))
        assert swung(reach, 0.2)[1] > 20 and swung(reach, 1.2)[1] < 6


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    all_parts = {"numbers": numbers, "model": model, "parts": parts, "ride": ride, "leaps": leaps, "stands": stands, "crane": crane, "sounds": sounds, "jolts": jolts, "cliffs": cliffs, "swing": swing}
    the_game = Game(sys.argv[1])
    the_maps = load(the_game)
    for part in sys.argv[2:] or all_parts:
        print("==", part)
        all_parts[part](the_game, the_maps)
