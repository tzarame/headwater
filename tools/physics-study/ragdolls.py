"""Falling bodies: parts, masses and joints of the PHY files, what the limits of a joint are counted from, which parts collide, the poses of
death, magnets and bodies on the maps. See docs/behaviour/map-physics.md, 3.8. Holds no game data.

python3 -P tools/physics-study/ragdolls.py "<folder that holds hl2>" [parts] [limits] [pairs] [origins] [deaths] [maps] [fading]      about 20 seconds
"""
import collections
import math
import os
import random
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE] + [os.path.join(HERE, "..", n) for n in ("model-study", "map-study")]
from anim import Skeleton, matrices  # noqa: E402
from bodies import blocks, cut, from_triangles, turn  # noqa: E402
from check_maps import load  # noqa: E402
from gamefiles import Game  # noqa: E402
from model import read_phy  # noqa: E402
from waters import CELL, Columns  # noqa: E402

Counter = collections.Counter
WAY = ["d1_trainstation_0%d" % i for i in range(1, 7)] + ["d1_canals_" + n for n in "01 01a 02 03 05 06 07 08 09 10 11 12 13".split()]
PEOPLE = ["models/%s.mdl" % n for n in ("police", "barney", "combine_soldier", "humans/group01/male_07", "humans/group01/female_01")]
BEASTS = ["models/%s.mdl" % n for n in ("zombie/classic", "headcrabclassic", "vortigaunt", "antlion")]


def product(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def back(a):
    return [list(c) for c in zip(*a)]


def vector(m):
    """a turn as an axis times degrees"""
    a = math.acos(max(-1, min(1, (m[0][0] + m[1][1] + m[2][2] - 1) / 2)))
    k = math.degrees(a / (2 * math.sin(a))) if 1e-6 < a < math.pi - 1e-6 else 0
    return [k * (m[2][1] - m[1][2]), k * (m[0][2] - m[2][0]), k * (m[1][0] - m[0][1])]


class Ragdoll:
    def __init__(self, game, path):
        phy = read_phy(game.read(path[:-4] + ".phy"))
        self.path, words = path, blocks(phy["text"])
        self.parts = [k for name, k in words if name == "solid"]
        self.joints = [(int(k["parent"]), int(k["child"]), [(float(k[a + "min"]), float(k[a + "max"])) for a in "xyz"], k) for name, k in words if name == "ragdollconstraint"]
        rules = re.search(r"collisionrules\s*\{(.*?)\}", phy["text"], re.S)
        self.pairs = rules and {tuple(sorted(int(v) for v in p.split(","))) for p in re.findall(r'"collisionpair"\s+"([^"]+)"', rules[1])}
        self.own = Skeleton(game, path)
        number = {b["name"].lower(): i for i, b in enumerate(self.own.bones)}
        self.bones = [number.get(k["name"].lower()) for k in self.parts]
        self.rest = matrices(self.own.bones, {})
        self.solids = phy["solids"]

    def turns(self, rows):
        """for every joint: its limits and the turn between its parts, from the rest pose, in the axes of the child, and two other readings"""
        for parent, child, limits, _ in self.joints:
            rest = product(back(self.turned(self.rest, parent)), self.turned(self.rest, child))
            now = product(back(rows[parent]), rows[child])
            yield limits, vector(product(back(rest), now)), vector(product(now, back(rest))), vector(now)

    def turned(self, m, part):
        return [r[:3] for r in m[self.bones[part]]]


def excess(limits, v):
    return max(max(low - x, x - high, 0) for x, (low, high) in zip(v, limits))


def everything(game, path):
    todo = [path]
    while todo:
        s = Skeleton(game, todo.pop(0))
        yield s
        todo += s.included


def parts(game, maps):
    files, axes, values, animated = Counter(), Counter(), collections.defaultdict(Counter), Counter()
    for path in sorted(p for p in game.index if p.endswith(".phy")):
        phy = read_phy(game.read(path))
        if len(phy["solids"]) == 1:
            files["one part"] += 1
            continue
        words = blocks(phy["text"])
        solids = [k for n, k in words if n == "solid"]
        files["many parts"] += 1
        files["with a part lighter than 1"] += min(float(k["mass"]) for k in solids) < 1
        for k in solids:
            for a in ("damping", "rotdamping", "inertia"):
                values[a][float(k[a])] += 1
        for n, k in words:
            if n == "animatedfriction":
                animated[" ".join("%s %g" % (a[12:], float(v)) for a, v in k.items())] += 1
            if n == "ragdollconstraint":
                for a in "xyz":
                    axes["locked" if float(k[a + "max"]) - float(k[a + "min"]) < 0.01 else "free, friction %g" % float(k[a + "friction"])] += 1
    print(dict(files), {a: v.most_common(3) for a, v in values.items()})
    print("axes of joints:", axes.most_common(5), "animated friction:", dict(animated))
    for path in PEOPLE + BEASTS + ["models/%s.mdl" % n for n in ("alyx", "headcrab", "zombie/classic_torso", "zombie/classic_legs", "humans/corpse1", "humans/charple01", "manhack", "combine_scanner")]:
        r = Ragdoll(game, path)
        mass, size = [float(k["mass"]) for k in r.parts], sum(float(k["volume"]) for k in r.parts) * 0.0254**3
        print("  %s: %d parts, %.0f kg from %.1f to %.1f, %.0f kg/m3, pairs that collide: %s" % (path[7:-4], len(mass), sum(mass), min(mass), max(mass), sum(mass) / size, "all but joined" if r.pairs is None else len(r.pairs)))


def settled(game, maps):
    """bodies that lay down in the game: `angleoverride` holds the turn of every part"""
    seen = set()
    for _, entities in maps.values():
        for e in entities:
            words = e.keys.get("angleoverride")
            if e.kind == "prop_ragdoll" and words and (e.keys["model"].lower(), words) not in seen:
                seen.add((e.keys["model"].lower(), words))
                w = words.split(",")
                yield Ragdoll(game, e.keys["model"].lower()), {int(w[k]): turn(w[k + 1].split()) for k in range(0, len(w) - 1, 2)}


def limits(game, maps):
    names = "from rest, axes of the child", "from rest, axes of the parent", "not from rest"
    for title, source in (("bodies that lie on the maps", settled(game, maps)), ("frames of movements", frames(game))):
        inside, total, beside = Counter(), 0, []
        for r, rows in source:
            for limit, *readings in r.turns(rows):
                total += 1
                inside.update(n for n, v in zip(names, readings) if excess(limit, v) <= 5)
                free = [i for i, (low, high) in enumerate(limit) if high - low > 2]
                if len(free) == 1:
                    beside.append(max(abs(readings[0][i]) for i in range(3) if i not in free))
        beside.sort()
        print("%s: %d joints, inside their limits (5 degrees more allowed): %s; hinges turn beside their axis by %.1f, 95 of 100 by less than %.1f" % (
            title, total, {n: "%.0f%%" % (100 * inside[n] / total) for n in names}, beside[len(beside) // 2], beside[int(len(beside) * 0.95)]))


def frames(game, many=50):
    rnd = random.Random(1)
    for path in PEOPLE + BEASTS:
        r = Ragdoll(game, path)
        found = [(s, s.animations[q["animations"][0]]) for s in everything(game, path) for q in s.sequences if q["animations"]]
        found = [(s, a) for s, a in found if not a["flags"] & 4]
        for s, a in rnd.sample(found, min(many, len(found))):
            m = matrices(r.own.bones, s.pose(a, rnd.randrange(a["frames"])), {b["name"]: i for i, b in enumerate(s.bones)})
            yield r, [r.turned(m, i) for i in range(len(r.parts))]


def placed(r, rows):
    """where every part of a body is, counted from the first one"""
    places, todo = {0: (0, 0, 0)}, list(r.joints)
    while todo:
        parent, child, *_ = joint = todo.pop(0)
        if parent not in places:
            todo.append(joint)
            continue
        a, b = r.rest[r.bones[parent]], r.rest[r.bones[child]]
        step = [sum(a[k][m] * (b[k][3] - a[k][3]) for k in range(3)) for m in range(3)]
        places[child] = [places[parent][k] + sum(rows[parent][k][m] * step[m] for m in range(3)) for k in range(3)]
    return places


def pairs(game, maps):
    deep = collections.defaultdict(list)
    for title, source in (("lying", settled(game, maps)), ("rest", ((r, None) for r in (Ragdoll(game, p) for p in PEOPLE + BEASTS)))):
        for r, rows in source:
            rows = rows or [r.turned(r.rest, i) for i in range(len(r.parts))]
            places = placed(r, rows)
            shapes, joined = [[from_triangles(p).moved(rows[i], places[i]) for p in s] for i, s in enumerate(r.solids)], {tuple(sorted(j[:2])) for j in r.joints}
            assert not (r.pairs or set()) & joined
            for i in range(len(shapes)):
                for k in range(i + 1, len(shapes)):
                    kind = "joined" if (i, k) in joined else "no collisionrules" if r.pairs is None else "listed" if (i, k) in r.pairs else "not listed"
                    deep[title, kind].append(max((cut(a, b) for a in shapes[i] for b in shapes[k] if all(a.low[n] < b.high[n] and a.high[n] > b.low[n] for n in range(3))), default=0))
    for k, v in sorted(deep.items()):
        print("  %s, %s: %d pairs of parts, %d deeper than 0.5, deepest %.1f" % (*k, len(v), sum(d > 0.5 for d in v), max(v)))
    r = Ragdoll(game, PEOPLE[0])
    print("  the pairs of police:", ", ".join("%s-%s" % tuple(r.parts[i]["name"].split("Bip01_")[-1] for i in p) for p in sorted(r.pairs)))


def origins(game, maps):
    """is `origin` of a body with `angleoverride` the place of its first part or of the model, whose first part stands higher: how far its lowest point is from the floor"""
    lifts = {"origin is the first part": [], "origin is the model": []}
    for name, (m, entities) in maps.items():
        lying = [e for e in entities if e.kind == "prop_ragdoll" and e.keys.get("angleoverride")]
        ground = lying and Columns(game, name)
        for e in lying:
            r, w = Ragdoll(game, e.keys["model"].lower()), e.keys["angleoverride"].split(",")
            rows = {int(w[k]): turn(w[k + 1].split()) for k in range(0, len(w) - 1, 2)}
            places, found = placed(r, rows), {n: [] for n in lifts}
            for i, solid in enumerate(r.solids):
                for p in solid:
                    body = from_triangles(p).moved(rows[i], places[i])
                    x, y = (e.point()[k] + (body.low[k] + body.high[k]) / 2 for k in (0, 1))
                    for title, up in zip(lifts, (0, r.rest[r.bones[0]][2][3])):
                        low = e.point()[2] + up + body.low[2]
                        below = [s[0] for s in ground.spaces((int(x // CELL), int(y // CELL))) if s[0] <= low + 24]
                        found[title] += [low - max(below)] if below else []
            for title, far in found.items():
                lifts[title] += [min(far)] if far else []
    for title, far in lifts.items():
        far.sort()
        print("  %s: %d bodies, lowest point over the floor: middle %.1f, from %.1f to %.1f, closer than 4: %d" % (title, len(far), far[len(far) // 2], far[0], far[-1], sum(abs(f) < 4 for f in far)))


def deaths(game, maps):
    """the four sequences deathpose_…: seven frames each; which way the head goes and which limb differs from frame 0"""
    r = Ragdoll(game, PEOPLE[0])
    number = {b["name"].split("Bip01_")[-1]: i for i, b in enumerate(r.own.bones)}
    limbs = {"left arm": "L_UpperArm", "right arm": "R_UpperArm", "left leg": "L_Thigh", "right leg": "R_Thigh"}
    for s in everything(game, PEOPLE[0]):
        for q in s.sequences:
            if q["name"].lower().startswith("deathpose_"):
                a, names = s.animations[q["animations"][0]], {b["name"]: i for i, b in enumerate(s.bones)}
                poses = [matrices(r.own.bones, s.pose(a, f), names) for f in range(a["frames"])]
                lean = [[m[number["Head1"]][k][3] - m[number["Pelvis"]][k][3] - poses[0][number["Head1"]][k][3] + poses[0][number["Pelvis"]][k][3] for k in (0, 1)] for m in poses]
                local = lambda m, bone: product(back([v[:3] for v in m[r.own.bones[number[bone]]["parent"]]]), [v[:3] for v in m[number[bone]]])
                far = lambda m, n: sorted(math.hypot(*vector(product(back(local(o, limbs[n])), local(m, limbs[n])))) for o in poses)[len(poses) // 2]  # against the middle frame
                most = [max(limbs, key=lambda n: far(m, n)) for m in poses]
                same = [f for f in range(1, len(poses)) if max(abs(x - y) for a, b in zip(poses[f - 1], poses[f]) for v, w in zip(a, b) for x, y in zip(v, w)) < 0.01]
                print("  %s: %d frames, %g a second; head goes forward, left: %s; bent most: %s; same as the frame before: %s" % (q["name"], a["frames"], a["fps"], ["%.0f %.0f" % tuple(v) for v in lean], most, same))


def magnets(game, maps):
    kinds, bodies = Counter(), Counter()
    for name in WAY:
        for i, e in enumerate(maps[name][1]):
            if e.kind == "phys_ragdollmagnet":
                force = float(e.keys["force"])
                print("  %s #%d: force %g, for 90 kg %.0f a second, radius %s%s%s" % (name, i, force, force / 90, e.keys["radius"], ", line" if e.flags & 2 else "", ", only " + e.keys["target"] if e.keys.get("target") else ""))
            if e.kind == "prop_ragdoll":
                bodies[e.keys["model"].lower().split("/")[-1][:-4], "not solid for the player" if e.flags & 4 else "solid"] += 1
            if e.kind.startswith("npc_"):
                kinds["maker" if "maker" in e.kind else "person", "fades" if e.flags & (16 if "maker" in e.kind else 512) else "stays"] += 1
    print("prop_ragdoll on the way:", dict(bodies), "corpses:", dict(kinds))


def fading(game, maps):
    """How many bodies the authors let lie on a map, and how many of its people have the bit that takes a body away"""
    limits, told, rows = Counter(), Counter(), []
    for name, (_, entities) in maps.items():
        managers = {e.name: e.keys["maxragdollcount"] for e in entities if e.kind == "game_ragdoll_manager"}
        people = [e for e in entities if e.kind.startswith("npc_") and e.kind not in ("npc_maker", "npc_template_maker") and not e.kind.startswith("npc_bullseye")]
        limits.update(managers.values())
        told.update(o[3] for e in entities for o in e.out if o[2].lower() == "setmaxragdollcount")
        rows += [(name, *managers.values(), "%d of %d" % (sum(e.flags & 512 > 0 for e in people), len(people)))] * bool(managers)
    print("  bodies a map may hold %s, told later %s\n  with the bit, on the maps with a limit: %s" % (dict(limits), dict(told), rows))
    assert max(int(k) for k in limits | told) == 8


if __name__ == "__main__":
    turned = vector(turn(("0", "30", "0")))
    assert max(abs(a - b) for a, b in zip(turned, (0, 0, 30))) < 1e-6
    g = Game(sys.argv[1])
    all_maps, sections = load(g), dict(parts=parts, limits=limits, pairs=pairs, origins=origins, deaths=deaths, maps=magnets, fading=fading)
    for section in sys.argv[2:] or sections:
        print("==", section)
        sections[section](g, all_maps)
