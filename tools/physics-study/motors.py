"""Motors of the maps and the stirrer of d1_canals_03: when a swimmer gets past its blades. See docs/behaviour/map-physics.md, 3.7. Holds no game data.

python3 -P tools/physics-study/motors.py "<folder that holds hl2>"      three seconds
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study")]
from bodies import brush_bodies, solids  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from model import read_solid  # noqa: E402

HALF = 16.0  # half the width of the player


def motors(maps):
    for name, (_, entities) in maps.items():
        named = {e.name: e for e in entities if e.name}
        for i, e in enumerate(entities):
            if e.kind == "phys_motor":
                target = named.get(e.keys.get("attach1", "").lower())
                hinge = any(x.kind == "phys_hinge" and x.keys.get("attach1", "").lower() == e.keys.get("attach1", "").lower() for x in entities)
                print("  %s #%d flags %d speed %s, spinup %s, inertiafactor %s, turns %s, own hinge %s" % (
                    name, i, e.flags, e.keys["speed"], e.keys.get("spinup"), e.keys.get("inertiafactor"), target.kind if target else None, hinge))
        for e in entities:
            if e.kind == "point_angularvelocitysensor":
                about = [m.keys["speed"] for m in entities if m.kind == "phys_motor" and m.keys["attach1"].lower() == e.keys["target"].lower()]
                print("  %s sensor of %s: threshold %s degrees/s, speed of the motor there %s" % (name, e.keys["target"], e.keys["threshold"], about))


def meets(shape, angle, x, y):
    """Does a box with half side HALF at (x, y) touch the shape (rectangles around the axis, half length and half width) turned by an angle"""
    c, s = math.cos(angle), math.sin(angle)
    for long, wide in shape:
        u, v = x * c + y * s, y * c - x * s
        reach = HALF * (abs(c) + abs(s))
        if abs(u) < long + reach and abs(v) < wide + reach and abs(x) < long * abs(c) + wide * abs(s) + HALF and abs(y) < long * abs(s) + wide * abs(c) + HALF:
            return True
    return False


def past(shape, turn, speed, side, phase, wall, mouth):
    """Swims out of the pipe along the wall to one side; True if no blade touches the swimmer"""
    x, y, t, step = 0.0, wall + mouth, 0.0, 0.01
    while abs(x) < 220:
        if y > wall - HALF:
            y = max(wall - HALF, y - speed * step)
        else:
            x += side * speed * step
        t += step
        if meets(shape, phase + turn * t, x, y):
            return False
    return True


def stirrer(maps):
    m, entities = maps["d1_canals_03"]
    thing = next(e for e in entities if e.name == "stinky_stirrer")
    motor = next(e for e in entities if e.kind == "phys_motor" and e.keys["attach1"].lower() == "stinky_stirrer")
    bodies, text = brush_bodies(m)[int(thing.keys["model"][1:])]
    points = [p for a, b in bodies for piece in read_solid(m.data, a, b) for p in piece[0].values()]
    far = max(math.hypot(x, y) for x, y, _ in points)
    x, y, z = thing.point()
    turn = float(motor.keys["speed"])
    print("the stirrer: axis (%.0f, %.0f), blades to %.0f from it, z %.0f to %.0f, %s kg; one turn in %.0f s, a blade passes every %.0f s" % (
        x, y, far, z + min(p[2] for p in points), z + max(p[2] for p in points), solids(text)[0]["mass"][:6], abs(360 / turn), abs(90 / turn)))
    wall = next(k for k in range(100, 400) if m.leaf((x, y + k, z))[1] or m.leaf((x + 60, y + k, z))[1])
    left, right = (next(k for k in range(1, 200) if m.leaf((x + side * k, y + wall + 40, z - 40))[1]) for side in (-1, 1))
    print("  the wall is %d from the axis: %d behind the ends of the blades; the pipe in it is %d wide" % (wall, wall - far, left + right))
    shape = ((127.0, 7.0), (7.0, 127.0), (23.0, 23.0))
    print("  stands as drawn: is the place in front of the pipe free", not meets(shape, 0, 0, wall - HALF))
    free = [not meets(shape, math.radians(k), 0, wall - HALF) for k in range(90)]
    print("  the place in front of the pipe is free for %.1f s of every %.1f" % (sum(free) / abs(turn), 90 / abs(turn)))
    for speed in (40, 60, 80, 100, 150, 200):
        good = [sum(past(shape, math.radians(way * turn), speed, 1, math.radians(k), wall, 40) for k in range(90)) / abs(turn) for way in (1, -1)]
        print("  swimming at %3d: out of the pipe to a side unharmed if one starts in %.1f s of every %.1f with the blades, %.1f against them" % (speed, max(good), 90 / abs(turn), min(good)))


def self_check():
    shape = ((100.0, 5.0),)
    assert meets(shape, 0, 100, 0) and not meets(shape, 0, 0, 30) and meets(shape, math.pi / 2, 0, 100)


if __name__ == "__main__":
    self_check()
    everything = load(Game(sys.argv[1]))
    motors(everything)
    stirrer(everything)
