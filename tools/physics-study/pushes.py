"""Pushes that maps give to things: env_physexplosion, and the rockfall of d2_coast_05; and what hanging things lose of their speed. See docs/behaviour/map-physics.md, 2.12 and 3.3. Holds no game data.

python3 -P tools/physics-study/pushes.py "<folder that holds hl2>"      10 seconds
"""
import collections
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE, os.path.join(HERE, "..", "map-study")]
from bodies import Scene, turn  # noqa: E402
from check_maps import Game, load  # noqa: E402

GRAVITY, FRICTION = 600, 0.8  # `boulder` and `dirt` have the same
ROCKS, POLE, AMBUSH = (229, 230, 231), 501, (-6163, -12111)


def point(e):
    return [float(v) for v in e.keys.get("origin", "0 0 0").split()]


def points(scene, e):
    rows, at = turn([float(v) for v in e.keys["angles"].split()]), point(e)
    return [p for b in scene.shape(e) for p in b.moved(rows, at).points]


def slide(start, pushes, speed):
    """Where a rock stops that lies on flat ground. A push brings the speed along its way up to `speed` and adds nothing to a rock that is that fast"""
    p, v, t, step, left = list(start), [0.0, 0.0], 0.0, 0.005, sorted(pushes)
    while left or any(v):
        while left and t >= left[0][0]:
            way = [a - b for a, b in zip(p, left.pop(0)[1])]
            way = [w / math.hypot(*way) for w in way]
            more = max(0, speed - v[0] * way[0] - v[1] * way[1])
            v = [v[k] + way[k] * more for k in (0, 1)]
        fast = math.hypot(*v)
        v = [k * max(0, fast - FRICTION * GRAVITY * step) / fast for k in v] if fast else v
        p, t = [p[0] + v[0] * step, p[1] + v[1] * step, p[2]], t + step
    return p


def fall(length, tilt, speed=0):
    """Seconds until a thin pole lies, with a tilt in degrees and the speed of its middle"""
    a, w, t = math.radians(tilt), speed / (length / 2), 0
    while a < math.pi / 2:
        w += 1.5 * GRAVITY / length * math.sin(a) * 0.001
        a, t = a + w * 0.001, t + 0.001
    return t


def rockfall(game, m, entities):
    scene = Scene(game, m, [], {})
    named = collections.defaultdict(list)
    for e in entities:
        named[e.name].append(e)
    puffs = [point(e) for e in named["dust_rockfall_smoke"]]
    relay = named["relay_start_rockfall"][0]
    pushes = [(float(o[4]), point(e)) for o in relay.out for e in named[o[1]] if e.kind == "env_physexplosion"]
    print("pushes of the rocks:", pushes)
    for speed in (200, 250, 300, 350, 400, 1000):
        out = []
        for i in ROCKS:
            corners = points(scene, entities[i])
            start = [(min(p[k] for p in corners) + max(p[k] for p in corners)) / 2 for k in range(3)]
            end = slide(start, pushes, speed)
            out.append("(%d, %d) after %d, %d from the dust, %d from the ambush" % (*end[:2], math.dist(end[:2], start[:2]), min(math.dist(end[:2], p[:2]) for p in puffs), math.dist(end[:2], AMBUSH)))
        print("  %d: %s" % (speed, "; ".join(out)))
    corners = points(scene, entities[POLE])
    low, high = min(p[2] for p in corners), max(p[2] for p in corners)
    foot, top = ([p for p in corners if a <= p[2] <= b] for a, b in ((low, low + 4), (high - 12, high)))
    foot, top = ([sum(p[k] for p in q) / len(q) for k in range(3)] for q in (foot, top))
    tilt, length, yaw = math.degrees(math.atan2(math.dist(foot[:2], top[:2]), top[2] - foot[2])), math.dist(foot, top), math.atan2(top[1] - foot[1], top[0] - foot[0])
    print("pole: %d long, leans by %.1f degrees to %d; lies after %.1f s by itself, %.1f with 211 units/s; its top is then at (%d, %d)" % (
        length, tilt, math.degrees(yaw), fall(length, tilt), fall(length, tilt, 211), foot[0] + length * math.cos(yaw), foot[1] + length * math.sin(yaw)))


def swings(game, entities):
    """The two swings that d1_trainstation_02 pushes when the player comes: how far they would go by the rule, with `massscale` and without, and by a rule of their own"""
    hanging = math.sqrt(GRAVITY / 110)      # a pendulum of 110 units, 3.6
    for e in entities:
        if e.kind == "env_physexplosion" and e.keys.get("targetentityname", "").startswith("swing_seat"):
            seat = next(t for t in entities if t.name == e.keys["targetentityname"])
            mass, strength = float(re.search(rb'"mass"\s+"([\d.]+)"', game.read(seat.keys["model"].lower()[:-3] + "phy"))[1]), float(e.keys["magnitude"])
            ways = {"with massscale": strength * 296 / mass / float(seat.keys["massscale"]), "without": strength * 296 / mass, "times 200": strength * 200}
            print("  %s: %.0f kg, massscale %s, magnitude %g; goes to each side:" % (seat.name, mass, seat.keys["massscale"], strength), {k: "%.1f units, %.1f degrees at %.1f a second" % (v / hanging, math.degrees(v / hanging / 110), v) for k, v in ways.items()})


def losses(maps):
    """`damping` and `rotdamping` that the authors gave to things on the maps themselves, all of them hang on joints: 3.3"""
    found = {"damping": [], "rotdamping": []}
    for name, (_, entities) in sorted(maps.items()):
        for i, e in enumerate(entities):
            words = re.split(r"\s*,\s*", e.keys.get("overridescript", "").lower())
            own = {k: float(v) for k, v in zip(words[::2], words[1::2]) if k in found}
            if own:
                print("  %s #%d %s %s: %s" % (name, i, e.kind, e.name, own))
                for k, v in own.items():
                    found[k] += [v] if v else []
    mean = {k: math.exp(sum(map(math.log, v)) / len(v)) for k, v in dict(found, both=sum(found.values(), [])).items()}
    print("  the middle by multiplying, without zeros:", {k: round(v, 2) for k, v in mean.items()})
    spin = 150 / 39.5       # a player who walks pushes the end of a wing of the turnstile
    print("  the turnstile after that, by the share it loses in a second:", {k: "%.1f turns, slower than 5 degrees a second after %.1f s" % (spin / k / math.tau, math.log(math.degrees(spin) / 5) / k) for k in (0.25, 0.5, 1)})
    assert 0.45 < mean["both"] < 0.65


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    assert slide((100, 0, 0), [(0, (0, 0, 0))], 480)[0] - 100 - 480**2 / (2 * FRICTION * GRAVITY) < 2
    game = Game(sys.argv[1])
    maps = {n: v for n, v in load(game).items() if not n.startswith("background") and not n.endswith("_camera")}
    all_of = [(n, e) for n, (_, entities) in sorted(maps.items()) for e in entities if e.kind == "env_physexplosion"]
    aimed = [e for _, e in all_of if e.keys.get("targetentityname")]
    strong = [float(e.keys["magnitude"]) for _, e in all_of]
    print("env_physexplosion: %d, with a target %d; magnitude above 100: %d, above 1000: %d; bit 2 (push the player): %d" % (
        len(all_of), len(aimed), sum(s > 100 for s in strong), sum(s > 1000 for s in strong), sum(e.flags & 2 > 0 for _, e in all_of)))
    print("radius:", collections.Counter(float(e.keys.get("radius") or 0) for _, e in all_of).most_common(5))
    print("env_physimpact:", collections.Counter(n for n, (_, entities) in maps.items() for e in entities if e.kind == "env_physimpact"))
    rockfall(game, *maps["d2_coast_05"])
    print("swings:")
    swings(game, maps["d1_trainstation_02"][1])
    print("what hanging things lose:")
    losses(maps)
