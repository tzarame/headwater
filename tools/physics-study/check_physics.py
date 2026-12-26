"""Repeats the counts of docs/behaviour/map-physics.md on an installed game. Holds no game data.

python3 -P tools/physics-study/check_physics.py <game folder> [map ...]

Without maps: all of them, about a minute on one core.
"""
import collections
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bodies import Grid, Scene, brush_bodies, cut, deepest, from_planes, solids  # noqa: E402
from check_maps import FIRST, load  # noqa: E402
from gamefiles import Game, clean  # noqa: E402
from model import read_phy, read_solid  # noqa: E402

UNIT = 0.0254**3  # cubic metres in a cubic unit of the map
LIMITS = (0.03, 0.1, 0.25, 0.5, 1, 2, 4, 8)
LIFTS = (0, 0.25, 0.5, 1, 2, 4, 8, 16, 32, 64)
JOINTS = ("phys_hinge", "phys_ballsocket", "phys_constraint", "phys_lengthconstraint", "phys_slideconstraint", "phys_ragdollconstraint", "phys_pulleyconstraint")
FROZEN = {"func_physbox": 32768, "prop_ragdoll": 16384}
ASLEEP = {"func_physbox": 4096, "prop_ragdoll": 65536}
DEBRIS = {"func_physbox": 16384}


def number(e, key):
    try:
        return float(e.keys.get(key) or 0)
    except ValueError:
        return 0


def state(e):
    if e.flags & FROZEN.get(e.kind, 8) or number(e, "forcetoenablemotion") > 0 or number(e, "damagetoenablemotion") > 0:
        return "frozen"
    return "asleep" if e.flags & ASLEEP.get(e.kind, 1) else "awake"


def surfaces(game):
    out = {}
    for name in ("surfaceproperties", "surfaceproperties_hl2"):
        text = re.sub(r"//[^\n]*", "", game.read("scripts/%s.txt" % name).decode("latin1"))
        for kind, body in re.findall(r'"?([\w.]+)"?\s*\{(.*?)\}', text, re.S):
            keys = {k.lower(): v for k, v in re.findall(r'"([^"]*)"\s+"([^"]*)"', body)}
            out[kind.lower()] = {**out.get(keys.get("base", "default").lower(), {}), **keys}
    return out


def volume(pieces):
    total = 0
    for p, corners in pieces:
        for a, b, c in corners:
            a, b, c = p[a], p[b], p[c]
            total += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6
    return total


def spread(values):
    v = sorted(values)
    return "min %.2f, 5%% %.2f, quarter %.1f, middle %.1f, three quarters %.1f, 95%% %.0f, max %.0f" % tuple(v[min(len(v) - 1, int(q * len(v)))] for q in (0, 0.05, 0.25, 0.5, 0.75, 0.95, 1))


def masses(game, maps):
    kinds, same, exact, plain, whole, capped = surfaces(game), 0, 0, 0, 0, 0
    brush = {}
    for name, (m, _) in maps.items():
        for k, (bodies, text) in brush_bodies(m).items():
            if k:
                (keys,) = solids(text)
                brush[name, k] = mass = float(keys["mass"])
                declared = float(keys["volume"])
                whole += 1
                same += abs(volume([p for a, b in bodies for p in read_solid(m.data, a, b)]) / declared - 1) < 0.01
                kind = kinds[keys["surfaceprop"].lower()]
                if mass >= 50000:
                    capped += 1
                elif "thickness" not in kind:
                    plain += 1
                    exact += abs(mass / (declared * UNIT * float(kind["density"])) - 1) < 0.01
    print("brush models with a mass %d, volume as declared %d, at the limit of 50000 kg %d; without thickness %d, of them mass = volume * density %d" % (whole, same, capped, plain, exact))
    phy, same, whole = {}, 0, 0
    for path in game.index:
        if path.endswith(".phy") and (data := game.read(path)):
            r = read_phy(data)
            phy[path[:-4]] = keys = solids(r["text"])
            if len(keys) == 1 and float(keys[0]["volume"]) > 1:
                whole += 1
                same += abs(volume(r["pieces"]) / float(keys[0]["volume"]) - 1) < 0.01
    print("PHY files %d, of one body %d, volume as declared %d" % (len(phy), whole, same))

    def mass(name, e):
        model = e.keys["model"]
        own = brush[name, int(model[1:])] if model[0] == "*" else sum(float(k["mass"]) for k in phy[clean(model)[:-4]])
        script = re.match(r"mass,\s*([\d.]+)", e.keys.get("overridescript", ""))
        return (float(script[1]) if script else own) * (number(e, "massscale") or 1)

    for title, chosen in (("first maps", [n for n in FIRST if n in maps]), ("all given maps", maps)):
        for kind in ("prop_physics", "func_physbox"):
            values = [mass(n, e) for n in chosen for e in maps[n][1] if e.kind.startswith(kind)]
            if values:
                print("%s, %s: %d, kg: %s; not over 35: %d" % (title, kind, len(values), spread(values), sum(v <= 35 for v in values)))


def study(game, name, maps, models):
    """cuts: (depth, thing, its state, kind and number of the other, state of the other); lifts: how far below the support is"""
    m, entities = maps[name]
    scene, movers, cuts, lifts = Scene(game, m, entities, models), Grid(), [], {}
    for k, t in enumerate(scene.moving):
        movers.add(*t.box(), k)
    for k, t in enumerate(scene.moving):
        low, high = t.box()
        for other in scene.still.near(low, high):
            if depth := deepest(t, other):
                cuts.append((depth, t.number, state(t.entity), other.kind, other.number, ""))
        others = [scene.moving[j] for j in movers.near([low[0], low[1], low[2] - 64], high) if j != k]
        for other in others:
            if other.number > t.number and (depth := deepest(t, other)):
                cuts.append((depth, t.number, state(t.entity), other.kind, other.number, state(other.entity)))
        others += scene.still.near([low[0], low[1], low[2] - 64], high)
        lifts[t.number] = next((s for s in LIFTS if any(deepest(t, other, -s) for other in others)), None)
    return cuts, lifts, sum(len(t.bodies) for t in scene.moving)


def joints(entities):
    """(entity, [numbers of attached things or None for the world])"""
    names = {e.name: i for i, e in enumerate(entities) if e.name}
    for e in entities:
        if e.kind in JOINTS:
            ends = [e.keys.get(k, "").lower() for k in ("attach1", "attach2")]
            if all(not n or n in names for n in ends):
                yield e, [names.get(n) for n in ends]


def report(maps, found):
    held, evidence = collections.defaultdict(set), collections.defaultdict(list)
    for name, (cuts, *_) in found.items():
        entities = maps[name][1]
        world, pairs = collections.defaultdict(float), {}
        for depth, a, _, kind, b, other in cuts:
            if not other:
                world[a] = max(world[a], depth)
            if other or kind not in ("brush", "ground", "prop_static"):
                pairs[a, b] = pairs[b, a] = depth
        for e, (a, b) in joints(entities):
            if (a is None) != (b is None):
                thing = b if a is None else a
                if entities[thing].kind.startswith(("prop_physics", "func_physbox")):
                    evidence["one end is the world", bool(e.flags & 1)].append(world[thing])
                    if e.flags & 1:
                        held[name].add((thing, None))
            elif a is not None:
                evidence["two things", bool(e.flags & 1)].append(pairs.get((a, b), 0))
                if e.flags & 1:
                    held[name] |= {(a, b), (b, a)}
    for (ends, flag), v in sorted(evidence.items()):
        print("joints, %s, flag 1 %s: %d, already cut deeper than 0.1: %d" % (ends, "set" if flag else "not set", len(v), sum(d > 0.1 for d in v)))

    for title, chosen in (("first maps", [n for n in FIRST if n in found]), ("all given maps", found)):
        states, rows, worst, lifts = collections.Counter(), collections.defaultdict(list), collections.defaultdict(float), collections.defaultdict(list)
        for name in chosen:
            entities, (cuts, below, _) = maps[name][1], found[name]
            jointed = {n for _, ends in joints(entities) for n in ends}
            for i, lift in below.items():
                states[entities[i].kind.replace("_override", ""), state(entities[i])] += 1
                if i not in jointed and entities[i].kind != "prop_ragdoll":
                    lifts[state(entities[i])].append(999 if lift is None else lift)
            for depth, a, here, kind, b, there in cuts:
                if entities[a].kind == "prop_ragdoll" or there and entities[b].kind == "prop_ragdoll":
                    continue
                if (a, b) in held[name] or not there and (a, None) in held[name]:
                    continue  # the joint keeps them from colliding
                light = entities[a].flags & DEBRIS.get(entities[a].kind, 4) and there and entities[b].flags & DEBRIS.get(entities[b].kind, 4)
                free = [i for i, s in ((a, here), (b, there)) if s in ("awake", "asleep")]
                what = "each other" if there else {"brush": "walls", "ground": "ground", "prop_static": "static models"}.get(kind, "entities")
                rows["debris with debris" if light else "free" if free else "frozen", what].append(depth)
                if free and not light:
                    for i in free:
                        worst[name, i] = max(worst[name, i], depth)
        print("\n" + title, dict(states))
        for key, v in sorted(rows.items()):
            print("  %-34s pairs %4d, deeper than %s: %s, deepest %.1f" % (", ".join(key), len(v), LIMITS, [sum(d > l for d in v) for l in LIMITS], max(v)))
        print("  free things that are cut: %d, deeper than %s: %s" % (len(worst), LIMITS, [sum(d > l for d in worst.values()) for l in LIMITS]))
        for key, v in sorted(lifts.items()):
            print("  %s, no joint: %d; support not farther than %s: %s" % (key, len(v), LIFTS, [sum(s <= l for s in v) for l in LIFTS]))
        if title == "first maps":
            for (name, i), depth in sorted(worst.items()):
                if depth > 1:
                    print("    %s #%d %s %s: %.1f" % (name, i, maps[name][1][i].name, maps[name][1][i].keys["model"].split("/")[-1], depth))
    most = max(found, key=lambda n: found[n][2])
    awake = {n: sum(state(maps[n][1][i]) == "awake" for i in found[n][1]) for n in found}
    print("\nmost things on a map: %d; most awake: %d; most convex pieces: %d on %s" % (max(len(f[1]) for f in found.values()), max(awake.values()), found[most][2], most))


def self_check():
    box = [(1, 0, 0, 8), (-1, 0, 0, 8), (0, 1, 0, 8), (0, -1, 0, 8), (0, 0, 1, 8), (0, 0, -1, 8)]
    a = from_planes(box)
    upright = ((1, 0, 0), (0, 1, 0), (0, 0, 1))
    slanted = ((0.70710678, -0.70710678, 0), (0.70710678, 0.70710678, 0), (0, 0, 1))
    assert len(a.points) == 8 and len(a.edges) == 3
    assert abs(cut(a.moved(upright, (0, 0, 15)), a) - 1) < 1e-6 and cut(a.moved(upright, (0, 0, 16)), a) == 0
    assert abs(cut(a.moved(upright, (0, 0, 20)), a, -5) - 1) < 1e-6
    assert abs(cut(a.moved(slanted, (18, 0, 0)), a) - (8 + 8 * 2**0.5 - 18)) < 1e-5


if __name__ == "__main__":
    self_check()
    g = Game(sys.argv[1])
    everything = load(g)
    if sys.argv[2:]:
        everything = {n: everything[n] for n in sys.argv[2:]}
    masses(g, everything)
    shapes = {}
    report(everything, {name: study(g, name, everything, shapes) for name in everything})
